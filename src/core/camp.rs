//! One camp: its colonists, zones, orders, workplaces and the loop that turns them into work.
//!
//! Each tick the camp
//! 1. re-derives the job board from its orders, zones, workplaces and the world (every [`PLAN_EVERY`]
//!    ticks) and looks for threats (every [`THREAT_EVERY`]),
//! 2. updates needs and safety and runs every colonist's current stage (walk there, work there for the
//!    stage's time, then act),
//! 3. hands idle colonists work (every [`DISPATCH_EVERY`] ticks): needs and gear first, then direct
//!    orders, then the board ranked by priority (hired profession first), urgency, the last kind of work
//!    (batching), skill and distance.
//!
//! The world is the source of truth: a blueprint part is done when the world shows its block, stock is
//! what containers hold, cargo is what the colonist carries. Claims, reservations and stages are
//! runtime state rebuilt after a load, so a reload can never duplicate or lose items; what a colonist
//! meant to do (its intent), its memory, bonds and levels are saved.

use super::blueprint::{self, Blueprint};
use super::event_scope::Sky;
use super::fertility::BedKind;
use super::hostility::{self, React, Response};
use super::jobs::{Action, BED2, Detail, Job, JobKey, MELEE2, REACH2, Stage};
use super::scheduler::Part;
use super::{Arg, Line};
use super::trip_load::TripLoad;
use super::people::{self, Bonds, CauseKind, EventKind, Memorial, Memory, Trait};
use super::traits;
use super::{
    BlockView, COOKABLE, CROPS, ColonistId, Counts, Creature, FUELS, Face, Pos, Priorities, Reason, Slot, ToolKind,
    Vec3, WORKS, Work, World, dist2, gear_rank, manhattan, nutrition, short,
};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// The save format's version.
pub const VERSION: u32 = super::silver::SILVER_VERSION;
/// Ticks between planning passes.
pub const PLAN_EVERY: u64 = 40;
/// Ticks between dispatch passes.
pub const DISPATCH_EVERY: u64 = 20;
/// Ticks between threat scans.
pub const THREAT_EVERY: u64 = 20;
/// Ticks between social updates (bonds, mood).
pub const SOCIAL_EVERY: u64 = 200;
/// BP1: ticks in the game hour a body heals by.
const BODY_HOUR: f32 = 1000.0;
/// Most assignments one dispatch pass makes (keeps path requests per tick bounded).
pub const ASSIGN_PER_PASS: usize = 3;

/// Not while fleeing, fighting, drafted, escaping or fighting a fire, nor a builder at its building.
pub(crate) fn may_crouch(c: &Colonist) -> bool {
    if c.leaving.as_ref().is_some_and(|l| l.escape) {
        return false;
    }
    let Some(task) = &c.task else { return true };
    match &task.kind {
        TaskKind::Draft | TaskKind::Flee => false,
        TaskKind::Job(k) if k.work() == Work::Build || super::fire_fighting::is_fire_work(k) => false,
        _ => !task.stages.front().is_some_and(|s| matches!(s.action, Action::Attack { .. })),
    }
}
/// The starting cap (MineColonies' `CITIZEN_LIMIT_DEFAULT`); research raises it up to [`MAX_CAP`] (`CITIZEN_LIMIT_MAX`).
pub const MAX_COLONISTS: usize = 25;
pub const MAX_CAP: usize = 500;
/// Camps (sites) one player may found.
pub const MAX_SITES: usize = 3;
/// A walk that gets no closer for this long fails with "No Path".
pub const STUCK_TICKS: u64 = 160;
/// The cells a walk remembers: going round among these is not getting anywhere.
const TROD_CELLS: usize = 8;
/// Still ticks before a builder in its own way steps aside, then before it tries a second spot.
const STILL_ASIDE: [u16; 2] = [2, 8];
/// Still ticks in its own way, or short of an item at its pickup spot, after which the job is given up (#680).
/// Still is not having moved 0.05 blocks: one slowed, pushed or waiting on a door moves sooner than this.
const STILL_GIVE_UP: u16 = 40;
/// A failed job waits this long before anyone retries it.
pub const BACKOFF_TICKS: u64 = 400;
/// Tend quality lost when a downed patient is treated on the ground (no bed could be reached).
pub const GROUND_PENALTY: f32 = 0.1;
/// A container a colonist could not walk to, or that took none of an item, is left alone this long.
pub const STORE_RETRY: u64 = 2400;
/// A builder keeps building with what it carries up to this many items before it goes to store them
/// (MineColonies' builders dump when their inventory fills, not after each block).
pub const BUILDER_LOAD: u32 = 64;
/// A miner or feller takes this much of something the stockpile lacks before its pack is full.
pub const UNLOAD_BATCH: u32 = 16;
/// How far off the next ripe crop or sheep may be for a load to be kept.
pub const GATHER_REACH: i32 = 16;

/// A seed that is only sown, never the produce itself.
fn is_sown_seed(item: &str) -> bool {
    CROPS.iter().any(|(seed, _)| *seed == item) && !super::crops::CROP_DEFS.iter().any(|d| d.produce == item)
}
/// How many pending blueprint parts are open for placement at once, in blueprint order.
pub const PLACE_WINDOW: usize = 6;
/// How far a builder places and breaks from: across the ground, and above and below its feet.
/// MineColonies' builders set blocks from where they stand and walk only when the site goes on out of
/// range, not up to every block.
pub const BUILD_RANGE: f64 = 8.0;
pub const BUILD_UP: f64 = 12.0;
pub const BUILD_DOWN: f64 = 5.0;
/// The most of one material a builder takes at once, and the most other materials with it.
pub const FETCH_STACK: u32 = 64;
pub const FETCH_KINDS: usize = 8;
/// Largest zone volume the planner scans.
pub const MAX_ZONE_VOLUME: i64 = 4096;
/// Walking speed for the brain's walk target; urgent work and fleeing go faster.
pub const SPEED: f64 = 0.6;
pub const RUN: f64 = 0.85;
/// Hunger and rest run 0..=100.
pub const FULL: f32 = 100.0;
pub const HUNGRY: f32 = 35.0;
pub const STARVING: f32 = 15.0;
/// Below this a colonist passing food eats it (#676): a vanilla steak, +40, still fits whole.
pub const SNACK: f32 = 60.0;
/// The longest a builder due to bed goes on with the blocks in its reach (#676).
pub const BED_GROUP_TICKS: u64 = 200;
/// Hunger lost per tick (40 a day).
pub const HUNGER_PER_TICK: f32 = 40.0 / 24000.0;
/// Rest lost per waking tick and gained per sleeping tick.
pub const TIRE_PER_TICK: f32 = 60.0 / 24000.0;
pub const REST_PER_TICK: f32 = 100.0 / 10000.0;
/// How near a monster must come before a colonist reacts (blocks).
pub const DANGER: f64 = 6.0;
pub const RESCUE_SAFE: f64 = 16.0;
/// Ticks between melee hits.
pub const HIT_EVERY: u32 = 20;
/// Approximate pace when weapon attributes are unavailable.
pub fn attack_pace(weapon: Option<&str>) -> u64 {
    match weapon {
        Some(w) if w.ends_with("_sword") => 13,
        Some(w) if w.ends_with("_axe") => 20,
        Some(_) => 10,
        None => 5,
    }
}
/// Most saplings remembered for replanting.
pub const MAX_STUMPS: usize = 256;

/// What kind of area a zone marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZoneKind {
    Stockpile,
    Farm,
    Restricted,
    /// Trees here are felled and replanted.
    Forest,
    /// Everything here is dug out, top layer first.
    Mine,
    /// Animals here are bred and sheared.
    Pasture,
}

impl ZoneKind {
    pub fn parse(s: &str) -> Option<ZoneKind> {
        match s {
            "stockpile" => Some(ZoneKind::Stockpile),
            "farm" => Some(ZoneKind::Farm),
            "restricted" => Some(ZoneKind::Restricted),
            "forest" => Some(ZoneKind::Forest),
            "mine" => Some(ZoneKind::Mine),
            "pasture" => Some(ZoneKind::Pasture),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ZoneKind::Stockpile => "Stockpile",
            ZoneKind::Farm => "Farm",
            ZoneKind::Restricted => "Restricted",
            ZoneKind::Forest => "Forest",
            ZoneKind::Mine => "Mine",
            ZoneKind::Pasture => "Pasture",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub id: u32,
    pub kind: ZoneKind,
    pub min: Pos,
    pub max: Pos,
}

impl Zone {
    pub fn new(id: u32, kind: ZoneKind, a: Pos, b: Pos) -> Zone {
        let min = [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])];
        let max = [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])];
        Zone { name: None, id, kind, min, max }
    }

    pub fn contains(&self, p: Pos) -> bool {
        (0..3).all(|i| p[i] >= self.min[i] && p[i] <= self.max[i])
    }

    pub fn contains_point(&self, p: Vec3) -> bool {
        (0..3).all(|i| p[i] >= self.min[i] as f64 && p[i] < self.max[i] as f64 + 1.0)
    }

    pub fn volume(&self) -> i64 {
        (0..3).map(|i| (self.max[i] - self.min[i] + 1) as i64).product()
    }

    pub fn cells(&self) -> impl Iterator<Item = Pos> + '_ {
        (self.min[1]..=self.max[1]).flat_map(move |y| {
            (self.min[0]..=self.max[0]).flat_map(move |x| (self.min[2]..=self.max[2]).map(move |z| [x, y, z]))
        })
    }

    pub fn center(&self) -> Pos {
        [(self.min[0] + self.max[0]) / 2, self.min[1], (self.min[2] + self.max[2]) / 2]
    }
}

/// A direct order to one colonist.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DirectOrder {
    /// Go there and stay.
    MoveTo(Pos),
    /// Take this job next when it's open.
    Prioritize(JobKey),
}

/// A blueprint placed in the world.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuildOrder {
    pub id: u32,
    pub blueprint: Blueprint,
    pub origin: Pos,
    pub rot: u8,
    /// The container haulers stage materials in; builders take from here first.
    pub staging: Option<Pos>,
    pub urgent: bool,
    pub done: bool,
    /// Clear blocks inside the footprint the blueprint doesn't have (an upgrade).
    #[serde(default)]
    pub clear: bool,
    /// Colonists who placed parts, for their memories.
    #[serde(default)]
    pub builders: Vec<ColonistId>,
    /// The ground the building may grow into: a hut's plot is its largest level's footprint, so the
    /// level 1 hut keeps room for its upgrades. None: its own bounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserve: Option<(Pos, Pos)>,
    /// B3: the stage last worked on (cached for screens; the planner reads it from the open parts).
    #[serde(default)]
    pub stage: super::construction::Stage,
    /// B3: build, upgrade, repair or remove.
    #[serde(default)]
    pub kind: super::construction::Kind,
    /// B3: higher goes first (MineColonies `priority`); ties by creation order.
    #[serde(default)]
    pub priority: i32,
    /// B3: the one builder working this order, and the hut it works from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed_by: Option<ColonistId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed_hut: Option<u32>,
    // REPAIR-RP3: a repair of recorded ghosts only; the damage record and preview treat the building as having no open order.
    #[serde(default)]
    pub ghosts: bool,
    #[serde(default)]
    pub clear_total: u32,
    #[serde(default)]
    pub fill_total: u32,
}

impl BuildOrder {
    /// Priority for sorting: `urgent` counts as 100 and up.
    pub fn rank(&self) -> i32 {
        if self.urgent { self.priority.max(100) } else { self.priority }
    }

    pub fn part_pos(&self, i: usize) -> Pos {
        self.at(self.blueprint.parts[i].at)
    }

    pub fn at(&self, offset: Pos) -> Pos {
        let r = blueprint::rotate(offset, self.rot);
        [self.origin[0] + r[0], self.origin[1] + r[1], self.origin[2] + r[2]]
    }

    /// The plot the order holds: its reserve, else its own bounds.
    pub fn plot(&self) -> (Pos, Pos) {
        self.reserve.unwrap_or_else(|| self.bounds())
    }

    /// The footprint's corners; the terminal a hut may set beside itself does not widen them.
    pub fn bounds(&self) -> (Pos, Pos) {
        let mut min = [i32::MAX; 3];
        let mut max = [i32::MIN; 3];
        let beside = self.terminal_part().filter(|_| self.blueprint.parts.len() > 1);
        for (i, part) in self.blueprint.parts.iter().enumerate() {
            if Some(i) == beside {
                continue;
            }
            let p = self.part_pos(i);
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
            let turn = part.facing.map(|f| (f + self.rot) % 4);
            for (other, _, _) in blueprint::companions(&part.block, p, turn) {
                for k in 0..3 {
                    min[k] = min[k].min(other[k]);
                    max[k] = max[k].max(other[k]);
                }
            }
        }
        (min, max)
    }

    /// The terminal part a hut's order adds to its building; the hub's is one of its own blocks.
    fn terminal_part(&self) -> Option<usize> {
        let part = self.blueprint.parts.iter().position(|p| p.block == super::net_hub::TERMINAL_BLOCK);
        part.filter(|_| super::net_hub::spoke(&self.blueprint))
    }

    pub fn terminal_cell(&self) -> Option<Pos> {
        self.terminal_part().map(|i| self.part_pos(i))
    }

    /// The ground nothing new may take: the plot, and the terminal that may stand outside it.
    pub fn held(&self) -> impl Iterator<Item = (Pos, Pos)> {
        std::iter::once(self.plot()).chain(self.terminal_cell().map(|c| (c, c)))
    }

    /// Candidate standing spots for placing part `i`, best first: outward from the building's centre on
    /// the dominant axis, at the origin's level, turned a quarter further on each retry.
    pub fn stand(&self, i: usize, attempt: u32) -> Pos {
        self.stand_at(self.part_pos(i), attempt)
    }

    pub fn stand_at(&self, p: Pos, attempt: u32) -> Pos {
        if self.blueprint.style.is_some() && attempt > 0 {
            // An imported building is walled or fenced in: after a failed try, from just outside it,
            // on the nearest side (MineColonies' builders work from around the site the same way).
            let (min, max) = union(self.bounds(), (p, p));
            let sides = [(p[0] - min[0], [min[0] - 1, p[2]]), (max[0] - p[0], [max[0] + 1, p[2]]), (p[2] - min[2], [p[0], min[2] - 1]), (max[2] - p[2], [p[0], max[2] + 1])];
            let mut order: Vec<_> = sides.to_vec();
            order.sort_by_key(|s| s.0);
            let (_, [x, z]) = order[(attempt as usize - 1) % 4];
            return [x, self.origin[1], z];
        }
        let (dx, dz) = (p[0] - self.origin[0], p[2] - self.origin[2]);
        let mut dir = if dx.abs() > dz.abs() { [dx.signum(), 0] } else { [0, if dz == 0 { 1 } else { dz.signum() }] };
        for _ in 0..(attempt % 4) {
            dir = [-dir[1], dir[0]];
        }
        [p[0] + dir[0] * 2, self.origin[1], p[2] + dir[1] * 2]
    }
}

/// XP per work type, saved as a list so saves with fewer work columns still load.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<u32>", into = "Vec<u32>")]
pub struct Xp(pub [u32; WORKS]);

impl From<Vec<u32>> for Xp {
    fn from(v: Vec<u32>) -> Self {
        let mut x = [0; WORKS];
        for (i, n) in v.into_iter().take(WORKS).enumerate() {
            x[i] = n;
        }
        Xp(x)
    }
}

impl From<Xp> for Vec<u32> {
    fn from(x: Xp) -> Self {
        x.0.to_vec()
    }
}

/// A colonist. What it carries and wears lives with its entity; everything else is here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Colonist {
    pub id: ColonistId,
    /// The entity's UUID; the adapter finds the entity by it.
    pub uuid: u128,
    pub name: String,
    pub priorities: Priorities,
    pub hunger: f32,
    #[serde(default)]
    pub saturation: f32,
    pub rest: f32,
    /// XP per work type, earned on confirmed jobs.
    pub xp: Xp,
    #[serde(default)]
    pub title_progress: super::titles::TitleProgress,
    pub bed: Option<Pos>,
    pub order: Option<DirectOrder>,
    /// #192: its own hostility response; `None` follows the colony's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<super::hostility::Response>,
    /// #192: drafted by a player (`draft.rs`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drafted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_order: Option<super::draft::DraftOrder>,
    /// The profession it was hired into, and the workplace.
    #[serde(default)]
    pub hired: Option<Work>,
    #[serde(default)]
    pub workplace: Option<u32>,
    #[serde(default)]
    pub traits: Vec<Trait>,
    #[serde(default)]
    pub passions: super::passions::Passions,
    /// PASSION3: how long its high skills have gone unpractised.
    #[serde(default, skip_serializing_if = "super::passions::Fading::is_clear")]
    pub fading: super::passions::Fading,
    #[serde(default)]
    pub backstory: super::backstories::Backstory,
    /// The work its past rules out, one bit per `Work::ALL` index (`settle_story`).
    #[serde(skip)]
    pub disabled_work: u32,
    #[serde(default)]
    pub perks: Vec<String>,
    #[serde(default)]
    pub memory: Memory,
    /// REL5: its milestones.
    #[serde(default)]
    pub journal: super::journal::Journal,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mentorship: Option<super::mentor::Mentorship>,
    #[serde(default)]
    pub bonds: Bonds,
    /// The job it was doing when its site unloaded; resumed first when it loads again.
    #[serde(default)]
    pub intent: Option<JobKey>,
    /// The blocks it works next, claimed ahead (#676).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<JobKey>,
    #[serde(default)]
    pub joined: u64,
    /// Day of the year, `0..social_days::YEAR`; given on the next daily pass when missing.
    #[serde(default)]
    pub birth_day: Option<u32>,
    #[serde(skip)]
    pub task: Option<Task>,
    /// What the colonist is doing or why it can't, for the roster.
    #[serde(skip)]
    pub status: Line,
    #[serde(skip)]
    pub asleep: bool,
    /// Health and mood as of the last social pass.
    #[serde(skip)]
    pub health: Option<(f32, f32)>,
    #[serde(skip)]
    pub mood: i32,
    #[serde(skip)]
    pub last_work: Option<Work>,
    /// The recreation meter, breakdown, play-skill training and reading policy.
    #[serde(default)]
    pub recreation: super::recreation::Recreation,
    /// A prisoner whose uniform was taken.
    #[serde(default)]
    pub stripped: bool,
    /// Badly hurt: it keeps to its bed, by day too, until mostly healed.
    #[serde(skip)]
    pub sick: bool,
    /// The hospital bed it lies in while sick (None: its own bed).
    #[serde(skip)]
    pub sickbed: Option<Pos>,
    /// AP0: the apparel layers worn; the underwear is always worn and never listed. A save without
    /// the field is a colonist from before AP0 and keeps its job outfit.
    #[serde(default)]
    pub apparel: super::apparel::Apparel,
    /// AP1-AP3: which garments it may wear and how it picks them (anything, worker, soldier).
    #[serde(default)]
    pub outfit: super::garments::Policy,
    /// GEAR: the combat device worn, and which one it should be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utility: Option<super::utility_gear::Worn>,
    #[serde(default, skip_serializing_if = "super::utility_gear::GearChoice::is_auto")]
    pub gear_choice: super::utility_gear::GearChoice,
    /// MED: per-colonist medicine allowance rule (defaults to `Smart`).
    #[serde(default)]
    pub medicine_policy: super::medical_policy::MedicinePolicy,
    /// MED: the colonist uses the camp default for its group instead of `medicine_policy`.
    #[serde(default)]
    pub medicine_follows: bool,
    /// RC1: set while the colonist is a prisoner (it wears the uniform and does no work).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prisoner: Option<super::prison::Prisoner>,
    /// RC1: a prisoner on its way out (released or escaped).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leaving: Option<super::jail::Leave>,
    /// RC1: what a warden or carrier is doing for the prison now (it takes the colonist off the job board).
    #[serde(skip)]
    pub duty: Option<super::jail::Duty>,
    /// MB1: mental breaks, mood buffs and resentment of the leader.
    #[serde(default)]
    pub mind: super::mind::Mind,
    /// #872: what it is inspired to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspiration: Option<super::inspirations::Inspiration>,
    /// DRUGS (#855): doses, tolerance, dependence and its policy.
    #[serde(default, skip_serializing_if = "super::tonics::TonicState::is_clear")]
    pub tonics: super::tonics::TonicState,
    /// B-1: timed mood thoughts.
    #[serde(default)]
    pub thoughts: super::thoughts::ThoughtBook,
    /// RM2: room impressiveness thoughts and the beauty need.
    #[serde(default)]
    pub room_mood: super::room_mood::RoomMood,
    /// BP1: the body, per part (an old save starts healthy), and the generator its wounds and healing roll.
    #[serde(default)]
    pub body: super::body::Body,
    #[serde(default = "default_body_rng")]
    pub body_rng: super::body::Rng,
    /// BP2: the operations ordered on this colonist (at most five).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ops: Vec<super::surgery::OpBill>,
    /// TS1-comfort: hypothermia and heatstroke.
    #[serde(default)]
    pub exposure: super::exposure::Exposure,
    /// Ash sickness severity, 0..=1.
    #[serde(default)]
    pub ash_sickness: f32,
    /// An eaten hunger effect still running: (ticks left, amplifier).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hunger_effect: Option<(u32, u8)>,
    /// TS2: a food poisoning in progress.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poison: Option<super::poison::Poison>,
    /// #683: the last meals and the foods that made this colonist sick.
    #[serde(default, skip_serializing_if = "super::diet::MealLog::is_empty")]
    pub meal_log: super::diet::MealLog,
    /// TS4: the body part in the hand (one at most; it is not a container and Cargo takes no parts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand: Option<super::part_spoil::HeldPart>,
    /// FIRE-F1: on fire (F3 runs it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub burning: Option<super::fire::Attached>,
    // VILLAGES-V2: tick of last zombie bite (set/cleared in Camp::attacked by V5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitten: Option<u64>,
    // KIDNAP (begin)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look_uuid: Option<u128>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleeper: Option<super::rumour::Sleeper>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_until: Option<u64>,
    // KIDNAP (end)
    #[serde(default)]
    pub last_slept: u64,
    // LIGHT1: tracked carried light level (0..=15), kind, and optional offhand light item.
    #[serde(skip)]
    pub carried_light: u8,
    #[serde(skip)]
    pub carried_light_kind: Option<super::lights::LightSourceKind>,
    #[serde(skip)]
    pub carried_light_item: Option<&'static str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_caravan: Option<super::caravan::CaravanId>,
    #[serde(default, skip_serializing_if = "super::schedule::DayPlan::is_clear")]
    pub day_plan: super::schedule::DayPlan,
    /// #896: the allowed area it keeps to; none is unrestricted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<u32>,
}

/// The placeholder generator of a colonist saved before BP1: [`Camp::body_pass`] seeds it from the UUID.
const BODY_RNG_UNSEEDED: u64 = 0x5eed;

fn default_body_rng() -> super::body::Rng {
    super::body::Rng::new(BODY_RNG_UNSEEDED)
}

impl Colonist {
    pub fn look_id(&self) -> u128 {
        self.look_uuid.unwrap_or(self.uuid)
    }

    pub fn is_child(&self, now: u64) -> bool {
        self.child_until.is_some_and(|u| now < u)
    }

    pub fn on_caravan(&self) -> bool {
        self.on_caravan.is_some()
    }

    /// Skill level (1-10) in a work type.
    /// Whether it stands guard (hired as one or given guard work): it keeps a weapon.
    pub fn guards(&self) -> bool {
        self.child_until.is_none() && (self.hired == Some(Work::Guard) || self.priorities.get(Work::Guard).is_some())
    }

    pub fn skill(&self, w: Work) -> u32 {
        people::level_for(self.xp.0[w.index()])
    }

    /// Debug: sets the skill in a work type to `level`, clamped to 1..=MAX_LEVEL (the XP becomes exactly that level's
    /// threshold); returns the level now.
    pub fn set_skill(&mut self, w: Work, level: i64) -> u32 {
        let level = level.clamp(1, people::MAX_LEVEL as i64) as u32;
        self.xp.0[w.index()] = people::xp_for(level);
        self.skill(w)
    }

    /// Character level (1-10) from all work.
    pub fn level(&self) -> u32 {
        people::character_level(&self.xp.0)
    }

    /// The body's capacities with hypothermia and heatstroke on top (TS1-comfort); the extra pain
    /// takes its share of consciousness as the body's own pain does.
    pub fn capacities(&self) -> super::body::Capacities {
        let mut c = self.body.capacities();
        super::ash_fall::apply(&mut c, self.ash_sickness);
        let pain = super::exposure::apply(&mut c, &self.exposure);
        if pain > 0.0 {
            c.consciousness *= (1.0 - pain).max(0.0);
        }
        c
    }

    /// Work speed multiplier for a work type.
    pub fn speed(&self, w: Work) -> f32 {
        people::speed(self.skill(w), self.mood, &self.traits)
    }

    /// Has a trait (an old save's name counts as the trait that replaced it).
    pub fn has(&self, t: Trait) -> bool {
        self.traits.iter().any(|x| x.canonical() == t.canonical())
    }

    pub fn has_perk(&self, name: &str) -> bool {
        self.perks.iter().any(|p| p == name)
    }
}

/// What a task is for.
#[derive(Clone, Debug, PartialEq)]
pub enum TaskKind {
    Job(JobKey),
    Eat,
    Sleep,
    Deposit,
    Order,
    Gear,
    Flee,
    /// RAIDS R5: standing at a spot during a raid or a rally (shelter, alert, rally, held post).
    Post,
    /// #671: resting at a spot off the building sites, pits and narrow ways.
    Loiter,
    /// #416: tending a wounded guest.
    TendGuest { guest: u128 },
    /// #192: a drafted colonist going to or holding its post.
    Draft,
    /// Playing: the activity, the game block it plays at, and its spot.
    Recreate { activity: super::recreation::Activity, venue: Option<Pos>, spot: Pos },
}

/// A colonist's current work, as stages.
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub kind: TaskKind,
    pub stages: VecDeque<Stage>,
    /// Stock this task has reserved and not yet taken: container, item, count.
    pub reserved: Vec<(Pos, String, u32)>,
    /// More jobs this trip does (combined hauls); claimed with the task.
    pub extra: Vec<JobKey>,
    /// Best squared distance to the current stage so far, and when it last improved.
    pub best: f64,
    pub since: u64,
    /// Work done at the current stage, in hundredths of a base tick.
    pub worked: u32,
    /// Where the last finished stage was (for who worked beside whom).
    pub last_at: Option<Pos>,
    /// The current stage has moved its stuck colonist once.
    pub rescued: bool,
    /// The path was searched again since the colonist last gained ground.
    pub repathed: bool,
    /// The block this task works at from beside it.
    pub bench: Option<Pos>,
    /// Vanilla dig progress per tick for the current stage, read once when it starts (None: not read yet).
    pub dig_rate: Option<Option<f32>>,
    /// Dig progress so far on the current stage; the block breaks at 1.0.
    pub dug: f32,
    /// Where it last moved to while in the way of its own work, and the ticks it has not moved since (runtime only).
    pub stood_at: Vec3,
    pub stood: u16,
    /// Times the current in-the-way stage moved its spot aside (runtime only).
    pub step_asides: u8,
    /// Cells a walk was lately in, when it last reached a new one or got nearer, its last walking tick, and whether
    /// it searched again since (runtime only).
    pub trod: Vec<Pos>,
    pub trod_at: u64,
    pub walked_at: u64,
    pub rewalked: bool,
}

impl Task {
    pub(crate) fn new(kind: TaskKind, stages: Vec<Stage>, reserved: Vec<(Pos, String, u32)>, now: u64) -> Task {
        Task { kind, stages: stages.into(), reserved, extra: Vec::new(), best: f64::INFINITY, since: now, worked: 0, last_at: None, rescued: false, repathed: false, bench: None, dig_rate: None, dug: 0.0, stood_at: [f64::MAX; 3], stood: 0, step_asides: 0, trod: Vec::new(), trod_at: now, walked_at: now, rewalked: false }
    }
}

/// A profession's workplace: a hut with its workstation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workplace {
    pub id: u32,
    pub work: Work,
    pub tier: u8,
    /// The hut's origin and rotation (upgrades build there).
    pub origin: Pos,
    pub rot: u8,
    /// The workstation block.
    pub station: Pos,
    /// The upgrade being built, if any.
    #[serde(default)]
    pub upgrading: Option<u32>,
    /// The MineColonies style it was built in (its upgrades are that style's next level).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// The building's own id (`baker`, `crusher`, ...; H1a) where it isn't its work's own hut: empty
    /// means the work's own (`Work::building`). Several buildings share a work's column.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub building: String,
}

impl Workplace {
    /// The building's id: its blueprint files' name and its hut block's.
    pub fn building_id(&self) -> &str {
        if self.building.is_empty() { self.work.building() } else { &self.building }
    }
}

/// A machine colonists operate: anything with an item inventory (vanilla or another mod's), loaded
/// and emptied only through the faces the player named, and only once authorized.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub id: u32,
    pub at: Pos,
    pub input: String,
    pub input_face: Face,
    pub output: String,
    pub output_face: Face,
    /// A tool the operator must hold (a mod's wrench), if any.
    #[serde(default)]
    pub tool: Option<String>,
    pub authorized: bool,
}

/// H2-research-tree: the camp's research state (the tree is `research_tree`).
pub use super::research_tree::Research;

/// The camp's runtime state: rebuilt after load.
#[derive(Clone, Debug, Default)]
pub struct Runtime {
    /// The kinds of tonic in the stores, as of the last social pass.
    pub tonic_stock: Vec<super::tonics::Tonic>,
    /// Barrels with mash that the last cask pass did not find among the stockpiles.
    pub casks_missed: std::collections::BTreeSet<Pos>,
    /// What to tell the player whose click was just refused.
    pub click_reply: Option<Line>,
    pub endgame: super::endgame::Live,
    pub shortcuts: std::collections::BTreeSet<(ColonistId, Pos)>,
    pub(crate) freed: std::collections::BTreeMap<ColonistId, super::benefits::Handoff>,
    pub(crate) totem_spent: bool,
    /// A body's things were dropped into the world: the camp is saved this tick, or a reload would drop them again.
    pub(crate) drops_landed: bool,
    /// EV32: whether the world may change now, and the drawn event's seed until the world applies it.
    pub politics_ready: bool,
    /// Biome and tracked blocks events filter on.
    pub event_ground: super::event_ground::EventGround,
    /// EV29: another camp in the world already holds the one sealed crypt.
    pub crypt_elsewhere: bool,
    pub politics: Option<u64>,
    /// Colonies this camp ranks as enemies (`allegiance::Relations`).
    pub hostile_colonies: Vec<u32>,
    pub caravan: super::caravan_trade::Links,
    pub rising: Vec<super::mobs::risen::Rise>,
    pub cure_no_doctor_notified: bool,
    pub cure_candidates: Vec<(u64, u128)>,
    pub cure_held: std::collections::BTreeSet<u128>,
    pub colony_chest_scan: super::colony_chests::Scan,
    /// #333: wild trees found so far and the scan row.
    pub wood_found: Vec<Pos>,
    pub wood_row: i32,
    /// #678: recipes found per item.
    pub craft_cache: HashMap<String, Vec<super::craft_permission::Candidate>>,
    /// #849: the last stock count for the bills, their recipes and when they were read, and why a bill waits.
    pub bill_stock: Option<super::bills::BillStock>,
    pub bill_recipes: super::bills::BillRecipes,
    pub bill_holds: super::bills::BillHolds,
    /// #497: the table recipes of the Foundry bows, best bow first, and when they were read.
    pub bow_recipes: Option<(u64, Vec<super::Recipe>)>,
    pub station_scans: super::craft_orders::StationScans,
    /// #711: held stock per container and item as (job, count), and the job being staged.
    pub craft_holds: HashMap<(Pos, String), Vec<(u32, u32)>>,
    pub craft_acting: Option<u32>,
    pub craft_retry: HashMap<String, u64>,
    pub craft_plans: super::recipes::planning::CraftPlans,
    /// Late answers to craft orders, one player each.
    pub craft_answers: Vec<(u128, Line)>,
    /// #706: bottles or powder of potion orders that could not be ordered, and why.
    pub brew_short: Vec<(String, super::recipes::jobs::CraftError)>,
    pub asks: super::colonist_requests::RequestRt,
    /// #683: when the colony next looks at its meals.
    pub diet_next: u64,
    /// #684: when the colony next measures what it lacks.
    pub needs_next: u64,
    /// B-corpses: graves in the camp's radius, the colonist carrying each lifted corpse, who saw which
    /// corpse when, records whose blocks are still to be taken away, the world-check cursor.
    pub graves: Vec<Pos>,
    pub carried_corpse: HashMap<u32, ColonistId>,
    /// Corpses a player just lifted, and (corpse, clicked block) just set down: both checked on the next corpse pass.
    pub corpse_lifted: Vec<u32>,
    pub corpse_delivered: Vec<(u32, Pos)>,
    pub corpse_seen: HashMap<(ColonistId, u32), u64>,
    pub removals: Vec<super::corpses::Corpse>,
    pub corpse_cursor: usize,
    /// Colonists that gave up or ran wild: they leave after the tick.
    pub walkouts: Vec<(ColonistId, super::mind::BreakKind)>,
    /// B-4: colonists the leader banished (a screen click or `/foundry banish`): they leave after the tick.
    pub banished: Vec<ColonistId>,
    /// `/foundry break`: a break to start now (a rage may name its target).
    pub force_break: Vec<(ColonistId, super::mind::BreakKind, Option<super::mind::Target>)>,
    pub board: Vec<Job>,
    /// An op asked for a traveller now.
    pub visit_now: bool,
    /// RC2/RC3: the trade's stockpile view and queued moves.
    pub trade: super::traders::TradeRt,
    /// Optional mods' building blocks this game has.
    pub mods: Vec<String>,
    pub claims: HashMap<JobKey, ColonistId>,
    /// H2-research-tree: the debug progress multiplier in percent (the `research_speed` rule; 0 = 100).
    pub research_speed: i32,
    pub reserved: HashMap<(Pos, String), u32>,
    /// Loose stacks on stockpile zones, scanned once per game tick: the tick and the stacks.
    pub ground_cache: std::cell::RefCell<Option<(u64, Vec<super::Loose>)>>,
    pub build_supply: super::build_supply::BuildSupply,
    pub backoff: HashMap<JobKey, (u64, Reason)>,
    /// Why an open Install bill (patient, bill) has no job: its part is missing or rotten.
    pub op_gaps: HashMap<(u32, u32), Reason>,
    pub stockpiles: Vec<Pos>,
    /// The last scan saw every place a store could be, so `stockpiles` is the whole list.
    pub stores_seen: bool,
    pub beds: Vec<Pos>,
    pub home_beds: Vec<Pos>,
    pub legacy_bed_claims: Vec<Pos>,
    /// Each head of a double bed with the other head of the same bed.
    pub bed_mates: Vec<(Pos, Pos)>,
    /// Those of `beds` that stand in a doctor's hut.
    pub doctor_beds: Vec<Pos>,
    /// Those of `beds` that are hospital beds.
    pub medical_beds: Vec<Pos>,
    /// Rooms found in the camp's buildings (RM1), kept up to date lazily.
    pub rooms: super::rooms::RoomBook,
    pub stations: Vec<Pos>,
    pub smelters: Vec<Pos>,
    pub tables: Vec<Pos>,
    /// #709: machine-run blocks the last scan saw, with their kind.
    pub slot_machines: Vec<Pos>,
    pub desks: Vec<Pos>,
    /// Fires burning in the camp.
    pub fires: Vec<Pos>,
    /// FIRE-F1: the fire model's runtime state.
    pub blaze: super::fire::FireRt,
    /// FIRE-F4: firefighting and the alarm.
    pub fight: super::fire_fighting::FightRt,
    /// FILTH-FL1: rules, the tick's write share and what waits for it.
    pub filth: super::filth::FilthRt,
    /// LIGHT1: dynamic/carried light settings mirrored from `Rules`.
    pub lights: super::lights::Settings,
    pub electric_freezers: Vec<Pos>,
    pub powered_lights: Vec<Pos>,
    pub powered_freezers: Vec<Pos>,
    pub powered_workshops: Vec<Pos>,
    pub powered_furnaces: Vec<Pos>,
    /// Revived bodies still to get their burst and chime.
    pub revival_bursts: Vec<Pos>,
    pub powered_telegraphs: Vec<Pos>,
    pub greenhouse: std::sync::Arc<super::hydroponics::Greenhouse>,
    pub defences: super::defences::DefenceRuntime,
    pub powered_beacons: Vec<Pos>,
    pub comms: super::comms::CommsRt,
    pub power: super::power::PowerSummary,
    pub power_repairs: Vec<super::power::PowerRepairRecord>,
    pub worn_converters: Vec<Pos>,
    /// Whether AE2 is installed (set by the engine each tick).
    pub ae2: bool,
    /// NET7: the hub's grid is working (set by the engine each tick).
    pub net_online: bool,
    /// NET10: huts with no free floor cell for a terminal, and when to look again.
    pub net_retry: HashMap<Pos, u64>,
    /// Why a standing hut has no terminal order yet, by hut origin.
    pub net_why: HashMap<Pos, Line>,
    /// NET11: the network as last read.
    pub net: super::net_stock::NetStock,
    /// NET8: the roads seen and the cable run planned under them.
    pub road: super::net_road::Survey,
    /// Litter for cleaners: cobwebs and snow on floors, with the block id.
    pub litter: Vec<(Pos, String)>,
    /// Works of art standing in the camp.
    pub art: Vec<Pos>,
    /// Sculptors' tables in the camp (RM5).
    pub sculpt_tables: Vec<Pos>,
    /// BN1: fabrication benches in the camp.
    pub benches: Vec<Pos>,
    /// Production blocks (workstation_rule data) the last scan saw, with their ids.
    pub production: Vec<(Pos, String)>,
    /// Those of them with no side to work from (read at each planning pass).
    pub walled_benches: Vec<Pos>,
    /// Benches (and sewing stations) no way led to from any side, until when.
    pub bench_unreachable: HashMap<Pos, u64>,
    /// Wild (unpenned, harmless) animals near the camp hunters may take.
    pub wild: Vec<Creature>,
    pub last_tick: Option<u64>,
    /// How far the world's day clock is ahead of the game time.
    pub day_ahead: i64,
    /// SCALE2: the id its passes are spread by (`scheduler::mark`); the world sets it.
    pub stagger: Option<u32>,
    /// SCALE2: what this tick costs, while the world times it.
    pub laps: Option<super::scheduler::Laps>,
    pub last_plan: Option<u64>,
    pub last_dispatch: Option<u64>,
    pub last_threats: Option<u64>,
    pub last_social: Option<u64>,
    /// BP1: ticks since the bodies last healed (they heal once per game hour).
    pub body_acc: f32,
    /// BP1: colonists whose body killed them (the kill is sent once).
    pub body_dead: Vec<ColonistId>,
    /// The entity kill reports `generic_kill`, so the real cause waits here for [`Camp::died`].
    pub death_causes: HashMap<ColonistId, &'static str>,
    /// B-4: where each colonist last was (for who witnessed a death).
    pub last_pos: HashMap<ColonistId, Pos>,
    /// C-downed-colonists: colonists lying down (derived from the body each hour and after each hit).
    pub downed: Vec<ColonistId>,
    /// Each downed colonist's wait for help and crawl (`crawl.rs`).
    pub crawl: HashMap<ColonistId, super::crawl::Crawl>,
    /// Hungry bedded patients with no food to bring: since when, and whether the camp was told.
    pub unfed: HashMap<ColonistId, (u64, bool)>,
    /// #192: when each archer last shot.
    pub shots: HashMap<ColonistId, u64>,
    pub bow_draws: super::bow_draw::Draws,
    /// #529: until when each colonist's shield is down after an axe hit.
    pub shield_disabled: HashMap<ColonistId, u64>,
    /// #529: colonists whose shield is raised now.
    pub shield_raised: std::collections::BTreeSet<ColonistId>,
    /// #529: colonists that already hopped for the swing under way.
    pub hopped: std::collections::BTreeSet<ColonistId>,
    /// Crossbow loads under way: colonist uuid to (tick the charge began, tick last seen).
    pub crossbow_loads: HashMap<u128, (u64, u64)>,
    /// Loaded crossbows being fired: colonist uuid to (tick last tried, refusals in a row, that crossbow's stamp).
    pub crossbow_refusals: HashMap<u128, (u64, u32, u64)>,
    /// C-downed-colonists: `(patient, carrier)` pairs being carried right now.
    pub carrying: Vec<(ColonistId, ColonistId)>,
    /// Colonists a player set down, waiting for their entity (`carried.rs`).
    pub set_down: Vec<(ColonistId, super::carried::SetDown)>,
    /// Strangers a player set on a bed or cot, until their entity is seen again.
    pub guest_set_down: Vec<(u128, Pos)>,
    /// C-downed-colonists: the downed list was read from the bodies since the camp loaded.
    pub downed_seen: bool,
    /// Containers a colonist found no path to, until when ([`STORE_RETRY`]).
    pub no_path: HashMap<(ColonistId, Pos), u64>,
    /// Colonists whose walk to food just failed: until when they leave such a container alone.
    pub eat_retry: HashMap<ColonistId, u64>,
    /// Until when no friend takes a patient another meal: after one arrives, or fails to.
    pub meal_retry: HashMap<ColonistId, u64>,
    /// When a doctor may try again to tend a guest it could not reach (#416).
    pub guest_retry: HashMap<u128, u64>,
    /// Colonists whose walk to bed just failed with NoPath: until when they wait before retrying.
    pub sleep_retry: HashMap<ColonistId, u64>,
    /// Builders finishing the blocks in reach though due to bed, since when.
    pub bed_wait: HashMap<ColonistId, u64>,
    /// Containers that took none of an item, until when.
    pub no_room: HashMap<(Pos, String), u64>,
    /// The colonist storage is being chosen for (set while it steps or is dispatched).
    pub acting: Option<ColonistId>,
    /// Items a hive hid from the acting colonist while the job in hand was staged.
    pub(crate) hive_hid: std::cell::RefCell<HashSet<String>>,
    /// Jobs a hive keeps a colonist from, until when; held with task_queue off too.
    pub(crate) hive_wait: HashMap<ColonistId, HashMap<JobKey, u64>>,
    /// Items and tools a colonist lately found only past a hive, until when.
    pub(crate) hive_lacks: HashMap<ColonistId, HashMap<String, u64>>,
    /// When a colonist outside its allowed area may next be walked back.
    pub(crate) area_back: HashMap<ColonistId, u64>,
    /// Per-tick cache of cells already occupied or claimed by colonists returning to an allowed area.
    pub(crate) area_taken: Option<(u64, HashSet<Pos>)>,
    /// Herd animals starving with nothing to eat in their allowed area: they may leave it.
    pub(crate) area_starved: HashSet<u128>,
    pub(crate) home: super::areas::HomeCache,
    /// Herd animals held in an allowed area, to be let go when it ends.
    pub(crate) area_held: HashSet<u128>,
    /// When garments last wore.
    pub last_wear: Option<u64>,
    /// When each colonist last looked through the wardrobe and found nothing to change.
    pub outfit_checked: HashMap<ColonistId, u64>,
    pub gear: super::utility_gear::GearRt,
    pub last_modules: Option<u64>,
    pub last_wealth: Option<u64>,
    /// Raids under way in the world's other settlements.
    pub raids_elsewhere: u32,
    /// B3: items a finished remove order gives back, paid into the stockpile on the next tick.
    pub refunds: Counts,
    /// M1: a cancel waiting for its confirming click (order, tick), and staging containers to empty.
    pub cancel_armed: Option<(u32, u64)>,
    pub returns: Vec<Pos>,
    /// Attempts per placement, to rotate the builder's standing spot.
    pub attempts: HashMap<JobKey, u32>,
    /// The last few "no path" failures (for `/foundry debug`): who, what and where.
    pub fails: Vec<String>,
    /// Stuck colonists already logged, by where they were heading.
    pub stuck_logged: HashSet<(ColonistId, Pos)>,
    /// AI2: colonists looked at for holes, their open cases and repairs.
    pub escape: super::escape::Rt,
    /// Monsters near the camp, and animals in its pastures, as of the last scan.
    pub threats: Vec<Creature>,
    /// RAIDS R5: raiders among the threats, alerts and the rally.
    pub defence: super::defence::DefenceRt,
    /// #670, #674: which monsters can be fought, the chases given up, and the targets nobody can walk to.
    pub reach: super::reach::ReachRt,
    pub animals: Vec<(u32, Creature)>,
    /// Tools jobs asked for and nobody had.
    pub tool_demand: BTreeMap<ToolKind, u32>,
    /// F57: the fisher's known ponds, when the next pond search may run, and what
    /// the hut page shows (a rod on a fisher, the most any carries, the nearest pond's distance).
    pub ponds: Vec<Pos>,
    pub pond_scan_at: u64,
    pub fish_rod: bool,
    /// #371: each beekeeper hut's hives, when they were last looked for, and the guano clock.
    pub apiary_hives: BTreeMap<u32, Vec<Pos>>,
    pub apiary_scan_at: Option<u64>,
    pub apiary_scanned: std::collections::BTreeSet<u32>,
    pub apiary_no_hive_notified: bool,
    pub guano_check_at: Option<u64>,
    pub fish_carry: u32,
    pub pond_dist: Option<i32>,
    pub fish_water: super::mobs::water::WaterCounts,
    /// Builder-made blocks (timber frame, shingles) unfinished orders still need, as of the last plan.
    pub made_need: Counts,
    /// Every item unfinished orders still have to place, as of the last plan (crafters make what's short).
    pub build_need: Counts,
    /// Every item still to place, whatever is staged or carried, and those items in the order wanted.
    pub build_wanted: Counts,
    pub demand: HashMap<u32, super::build_supply::Demand>,
    pub build_next: Vec<String>,
    /// A builder finished a block: give out work this tick; the planned blocks ran out: plan at once.
    pub dispatch_now: bool,
    pub replan: bool,
    /// #676: per-colonist queue counters, this tick's finished blocks (colonist, order) and the last report.
    pub queue_stats: HashMap<ColonistId, super::task_queue::QueueStats>,
    /// #750: (waiting, using) pairs turned away from a full station today.
    pub station_waits: HashMap<(ColonistId, ColonistId), super::station_contention::Tally>,
    /// Colonists already put off work by their day plan.
    pub off_shift: HashSet<ColonistId>,
    pub followups: Vec<(ColonistId, u32, bool)>,
    /// #676: orders whose last plan held back blocks a new plan could offer.
    pub windowed: std::collections::HashSet<u32>,
    pub queue_report_at: Option<u64>,
    pub queue_order_done: bool,
    pub queue_snapshot_sequence: u32,
    pub queue_snapshot_pending: Option<(u32, u32, u64, String)>,
    pub queue_snapshot_ready: Option<(u32, String)>,
    /// #676: blocks a player took out of a queue: that colonist leaves them until the tick given.
    pub queue_removed: Vec<(ColonistId, JobKey, u64)>,
    /// Transient failures for one worker only. Other workers may still take the job.
    pub retry_after: HashMap<ColonistId, HashMap<JobKey, u64>>,
    /// Material shortages reported by individual workers, grouped by order and item.
    pub material_wait: HashMap<u32, HashMap<String, HashMap<ColonistId, u64>>>,
    /// Which order owns a builder's displayed shortage, independent of retry deadlines.
    pub(super) material_status: HashMap<ColonistId, super::build_supply::MaterialStatus>,
    /// A colonist told to play an activity (`foundry play`), started at the next tick.
    pub force_play: Vec<(ColonistId, super::recreation::Activity)>,
    /// When this camp last planned (sister sites' needs date from their last plan).
    pub planned_at: u64,
    /// Block ids the survey has no use for, and the blocks the events asked for when it learnt that.
    pub dull: std::collections::HashSet<String>,
    pub dull_for: std::collections::BTreeSet<String>,
    /// The machine rows `dull` was learnt with.
    pub dull_rows: std::sync::Arc<super::recipes::machines::Machines>,
    /// #706: machines that refused a batch or never cooked it, and until when they are left alone.
    pub resting_machines: HashMap<Pos, u64>,
    /// This camp's place in the log of changed blocks.
    pub changes_read: u64,
    /// Courier loads put down at sister sites: site, item, count, when. They count toward a sister's
    /// need until its next plan has seen them.
    pub sent: Vec<(String, String, u32, u64)>,
    /// What each courier job in progress carries (from its task's drop-off stages).
    pub loads: HashMap<JobKey, u32>,
    pub mine_staffing: Vec<super::mine_ask::StaffingEvent>,
    /// When and where each colonist last finished a job (for bonds).
    pub last_done: HashMap<ColonistId, (u64, Pos)>,
    /// When and where each colonist last completed a teachable job.
    pub mentor_done: HashMap<ColonistId, (u64, Pos)>,
    /// What the camp is short of against its stock targets, as of the last plan.
    pub needs: Counts,
    /// The leader's other sites, as of this tick.
    pub sisters: Vec<std::sync::Arc<Sister>>,
    /// Chairs, game blocks, snow, water and shelves for recreation, as of the last rescan.
    pub grounds: super::recreation::Grounds,
    /// The prison's runtime state (RC1).
    pub jail: super::jail::JailRt,
    /// TS2: what each hauler's hands hold, as lots (the ledger's ages travel with the items).
    pub carry: HashMap<ColonistId, BTreeMap<String, Vec<super::perish::Lot>>>,
    /// TS2: when the ledger pass last ran.
    pub last_ledger: Option<u64>,
    /// TS2 debug (`/foundry rot set`): the rot clock multiplier (0 = off = 1).
    pub rot_scale: f32,
    /// TS1 debug (`/foundry debug temp`): temperatures forced for a test.
    pub temp_override: Vec<super::temperature::TempOverride>,
    /// TS2: items spoiled or weathered away since the camp started this session, and exposed containers.
    pub spoiled: u32,
    pub exposed: u32,
    /// TS2: blocks the world reported changed lately (the roof probes read them).
    pub roof_dirty: Vec<Pos>,
    /// TS2: where colonists vomited, until the pass sets the vomit decal.
    pub vomits: Vec<Pos>,
    /// TS2 debug: colonists to poison at the next pass.
    pub force_poison: Vec<ColonistId>,
    /// TS4: when the haulers' carried lots last rotted, and when the part pass last ran.
    pub last_carry: Option<u64>,
    /// The tick and answer of the last food-shortage look, for [`Camp::food_short_now`].
    pub food_short: std::cell::Cell<Option<(u64, bool)>>,
    pub last_parts: Option<u64>,
    /// RAIDS: the world's raid rules and evolution factor (set before each tick).
    pub raid_settings: super::raids::Settings,
    pub evolution: f64,
    /// RAIDS R6: active kidnapping carries and demand-expiry notes.
    pub kidnap: super::kidnap::KidnapRt,
    // KIDNAP (begin)
    pub rules: super::rules::Rules,
    pub captivity: super::captivity::CaptiveRt,
    pub quests: super::quests::QuestRt,
    // KIDNAP (end)
    // REPAIR-RP1
    /// The repair rules, the watch on attached blocks and what the cap dropped.
    pub damage: super::damage::DamageRt,
    // ---- ANIMALS
    /// The world's animal rules (set before each tick).
    pub animal_rules: super::animals::Settings,
    /// Knocked-out animals, animal bodies and tamed animals of the last scan.
    pub downed_animals: Vec<Creature>,
    pub dead_animals: Vec<Creature>,
    pub tamed_animals: Vec<Creature>,
    /// Cached `min_handling` per seen animal kind, for `animals::jobs::permitted`.
    pub animal_min_handling: BTreeMap<String, u8>,
    /// Animals being carried: handle to carrier.
    pub carried_animal: HashMap<u64, ColonistId>,
    pub butcher_tables: Vec<Pos>,
    pub animal_beds: Vec<Pos>,
    /// The 2x2 and 3x3 beds among `animal_beds`, by origin cell.
    pub animal_big_beds: BTreeMap<Pos, super::bed_place::BedState>,
    /// Loose stacks that are laid animal products (`animals::gather::laid_items`).
    pub laid_items: std::collections::BTreeSet<u64>,
    pub animal_spots: Vec<Pos>,
    pub feed_troughs: Vec<Pos>,
    pub feeding_spots: Vec<Pos>,
    pub wedding_spots: Vec<Pos>,
    /// Dining tables and campfires.
    pub party_spots: Vec<Pos>,
    pub infest_rules: super::infest::Settings,
    /// Rotting animal bodies that stink (published by engine::animals::corpse).
    pub rotting_animals: Vec<Pos>,
    /// RAIDS R3: what each raider of the running raid is doing.
    pub raid_move: super::raid_move::MoveRt,
    pub pvp: super::pvp::PvpRt,
    // VILLAGES-V2: turning colonists (V5), restored gear on hire (V5), and advancement notes (V7).
    pub turning: Vec<ColonistId>,
    pub restored_gear: Vec<(u128, u128)>,
    pub advancements: Vec<VillageAdvancement>,
    pub mob_rules: super::mobs::Settings,
    // W1-abandoned
    pub managers_in_range: Option<bool>,
    pub abandon_notice: Option<Line>,
    /// Orders paused by a protected block in their way: the block and its id.
    pub paused: HashMap<u32, (Pos, String)>,
    /// Lines for the colony's managers, told after the tick.
    pub notices: Vec<Line>,
    /// Upgrades whose missing materials were told once while the old building stands.
    pub held_notice: HashSet<u32>,
}

// VILLAGES-V2: advancement triggers drained by engine/village_extras.rs (V7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VillageAdvancement {
    HeroOfTheVillage,
    Trade,
}

/// Another site of the same leader, as couriers see it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sister {
    pub name: String,
    /// The container couriers deliver to.
    pub stockpile: Pos,
    pub needs: Counts,
    /// When its needs were worked out.
    pub planned: u64,
}

/// One camp (one site).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Camp {
    pub version: u32,
    /// Set by the silver migration until the stockpiled emeralds are exchanged.
    #[serde(default)]
    pub treasury_in_emeralds: bool,
    pub owner: u128,
    pub name: String,
    /// The camp's building style (a MineColonies theme such as `medievaloak`): its huts are built
    /// in it. None: Foundry's own huts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    pub center: Pos,
    /// The town hall block, once placed (`claims`: the colony's land is centred on it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hall: Option<Pos>,
    pub radius: i32,
    pub colonists: Vec<Colonist>,
    pub zones: Vec<Zone>,
    #[serde(default)]
    pub colony_chests: super::colony_chests::ColonyChests,
    pub orders: Vec<BuildOrder>,
    /// Cooked meals the cooks keep in the stockpile.
    pub meal_target: u32,
    #[serde(default)]
    pub loadouts: super::loadout::Loadouts,
    /// GEAR: smoke clouds, and the devices of the dead still to be laid down.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub smoke: Vec<super::utility_gear::Smoke>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gear_drops: Vec<super::utility_gear::GearDrop>,
    /// The Work window shows on/off boxes instead of priority numbers.
    #[serde(default)]
    pub simple_work: bool,
    /// MED: default medicine policy for newly recruited colonists.
    #[serde(default)]
    pub default_colonist_med: super::medical_policy::MedicinePolicy,
    /// MED: default medicine policy for newly captured prisoners.
    #[serde(default = "super::medical_policy::default_prisoner_policy")]
    pub default_prisoner_med: super::medical_policy::MedicinePolicy,
    /// MED: default medicine policy for guests (#416, `guest_care.rs`).
    #[serde(default)]
    pub default_guest_med: super::medical_policy::MedicinePolicy,
    /// MED: default medicine policy for tamed animals.
    #[serde(default = "super::medical_policy::default_animal_policy")]
    pub default_animal_med: super::medical_policy::MedicinePolicy,
    /// Everyone healthy gets medicine from the stockpile against illnesses (`dose_pass`).
    #[serde(default)]
    pub preventive_doses: bool,
    /// DRUGS3: who takes which tonic.
    #[serde(default, skip_serializing_if = "super::tonic_policy::PolicyBook::is_stock")]
    pub tonic_policies: super::tonic_policy::PolicyBook,
    /// DRUGS1: mash turning into ale.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub casks: Vec<super::tonic_casks::Cask>,
    pub next_id: u32,
    #[serde(default)]
    pub workplaces: Vec<Workplace>,
    #[serde(default)]
    pub machines: Vec<Machine>,
    #[serde(default)]
    pub memorials: Vec<Memorial>,
    /// B-corpses: the bodies lying about, rotting until buried, and the graves already taken.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corpses: Vec<super::corpses::Corpse>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revival_marks: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub migrated_bodies: Vec<super::legacy_bodies::Migration>,
    #[serde(default)]
    pub next_corpse: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub burials: Vec<super::corpses::Burial>,
    /// Where a body's things fell or a bill's product was left; haulers look there however far it is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body_piles: Vec<Pos>,
    /// Things off bodies that have not landed yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_drops: Vec<super::corpses::PendingDrop>,
    /// Bodies in bags: out of the colony, not buried.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bagged: Vec<super::net_cells::Bagged>,
    /// The named-grave spots (cell, facing) of each built graveyard hut, by workplace id.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub grave_spots: std::collections::BTreeMap<u32, Vec<(Pos, u8)>>,
    #[serde(default)]
    pub research: Research,
    /// TS1: fireplace fuel and placed-ice lifetimes.
    #[serde(default)]
    pub heating: super::heating::Heating,
    /// TS3: the ice boxes and the freezer complaint clock.
    #[serde(default)]
    pub freezer: super::icebox::Freezer,
    /// TS2: the rot ledger (ages per stack bucket per container).
    #[serde(default)]
    pub ledger: super::perish::Ledger,
    /// Where trees were felled, and the sapling each takes.
    #[serde(default)]
    pub stumps: Vec<(Pos, String)>,
    /// Targeted block orders from players; old saves have none.
    #[serde(default)]
    pub block_orders: Vec<super::jobs::BlockOrder>,
    #[serde(default)]
    pub next_block_order_id: u64,
    /// #333: the player's answers about cutting wild trees.
    #[serde(default)]
    pub wood: super::wood_permission::WoodRules,
    /// #511: the player's answer to starting a mine for a missing build material.
    #[serde(default)]
    pub mining: super::mine_ask::Rules,
    /// #515: mine zones (by corners) already reported as stopped, per hazard.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub mine_stops: std::collections::BTreeSet<(Pos, Pos, super::mine_hazard::Hazard)>,
    /// #687: the chosen level, finds and stops of each mine building's shaft.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mine_sites: Vec<super::mine_site::SiteState>,
    /// #678: which missing items colonists may craft, and the stock they never use up.
    #[serde(default)]
    pub crafting: super::craft_permission::CraftRules,
    /// #524: the player's explicit furnace orders.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub furnace_orders: Vec<super::furnace_orders::FurnaceOrder>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub machine_runs: Vec<super::recipes::run::MachineRun>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub craft_jobs: Vec<super::recipes::jobs::CraftJob>,
    /// #682: colonists' requests, promises and their log.
    #[serde(default, skip_serializing_if = "super::colonist_requests::RequestBook::is_empty")]
    pub asks: super::colonist_requests::RequestBook,
    /// #683: the foods the colony forbids.
    #[serde(default, skip_serializing_if = "super::diet::Diet::is_empty")]
    pub diet: super::diet::Diet,
    /// #684: how long each lack (a workshop's backlog, beds, a hospital, storage) has lasted.
    #[serde(default, skip_serializing_if = "super::colony_needs::Needs::is_empty")]
    pub needs: super::colony_needs::Needs,
    /// NET8: the cable the colony laid under its roads and terminals.
    #[serde(default, skip_serializing_if = "super::net_road::RoadCable::is_empty")]
    pub road_cable: super::net_road::RoadCable,
    /// Legacy invited players: migrated to Officers in `permissions` on load, then empty (H2).
    #[serde(default)]
    pub members: Vec<u128>,
    /// B3-colony-distance: chunks the claim reaches around the hall (set to `initial_colony_size` at founding).
    #[serde(default = "default_claim_radius")]
    pub claim_radius: i32,
    /// H2-permissions: ranks and what each may do.
    #[serde(default)]
    pub permissions: super::permissions::Permissions,
    /// SCALE1: whether the settlement's time runs.
    #[serde(default, skip_serializing_if = "super::timing::SettlementClock::is_new")]
    pub clock: super::timing::SettlementClock,
    /// SCALE2: an operator's own caps for this settlement.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub caps: super::scheduler::CapOverrides,
    /// STORY: the storyteller, its next major threat, the adaptation and the counted wealth.
    #[serde(default)]
    pub story: super::storyteller::StoryState,
    /// #192: the colony's default hostility response.
    #[serde(default)]
    pub response: super::hostility::Response,
    /// Stock targets: how many of an item the camp keeps; couriers fill them from sister sites.
    #[serde(default)]
    pub wants: BTreeMap<String, u32>,
    /// A traveller staying at the camp who would join for a gift.
    #[serde(default)]
    pub visitor: Option<Visitor>,
    /// When the last traveller came or left.
    #[serde(default)]
    pub last_visit: u64,
    /// Colony-wide mood from executions: points and the tick they wear off (RC1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guilt: Vec<(i32, u64)>,
    /// B-3: captives in transit to a cot (saved; the carrier's duty is not).
    #[serde(default, skip_serializing_if = "super::jail::JailSave::is_empty")]
    pub jail_save: super::jail::JailSave,
    /// AP1: the garments in the stockpile (and in carried cargo), with their quality, wear and taint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wardrobe: Vec<super::garments::Garment>,
    /// AP1: garments dropped by the dead, whose items have not reached a stockpile yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limbo: Vec<super::garments::Garment>,
    /// Colony rule: colonists strip bodies before burial.
    #[serde(default = "strip_default")]
    pub strip_before_bury: bool,
    /// The last garment id given out.
    #[serde(default)]
    pub next_garment: u32,
    /// RC2/RC3: the caravan at the camp, the guests, the event schedule.
    #[serde(default)]
    pub trade: super::traders::TradeState,
    /// B-2: this camp's goodwill with the nine world factions (empty or four rows in older saves; filled on the first tick).
    #[serde(default)]
    pub factions: super::factions::FactionBook,
    /// Sculptures waiting to be carved and standing in the camp (RM5).
    #[serde(default, skip_serializing_if = "super::sculpture::Studio::is_empty")]
    pub studio: super::sculpture::Studio,
    /// The garments the player ordered from the Tailor.
    #[serde(default)]
    pub sewing: super::tailoring::SewBills,
    /// The banner patterns the player ordered at the colony's looms.
    #[serde(default, skip_serializing_if = "super::loom_orders::LoomBills::is_empty")]
    pub looming: super::loom_orders::LoomBills,
    /// #526: the potions and enchantments the player ordered.
    #[serde(default, skip_serializing_if = "super::arcana_orders::ArcanaBills::is_empty")]
    pub arcana: super::arcana_orders::ArcanaBills,
    /// #525: the repairs and upgrades the player ordered.
    #[serde(default, skip_serializing_if = "super::smith_orders::SmithBills::is_empty")]
    pub smithy: super::smith_orders::SmithBills,
    #[serde(default, skip_serializing_if = "super::armour_orders::ArmourOrders::is_empty")]
    pub armour_orders: super::armour_orders::ArmourOrders,
    /// BN1: the prosthetics and bionics on order at the fabrication benches.
    #[serde(default, skip_serializing_if = "super::fabrication::Orders::is_empty")]
    pub fabrication: super::fabrication::Orders,
    /// The butcher table's bills (on or off, meat limit).
    #[serde(default, skip_serializing_if = "super::animals::butcher::Bills::is_default")]
    pub butcher_bills: super::animals::butcher::Bills,
    /// MB1: the camp's mental-break rules (the leader-rage threshold).
    #[serde(default)]
    pub mind_rules: super::mind::MindRules,
    /// H2: hut settings and the request board.
    #[serde(default)]
    pub modules: super::modules::Modules,
    /// Dated events for the town hall's overview (`chronicle`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chronicle: Vec<super::chronicle::Entry>,
    /// #758: the last finished bench piece and doctor's visit.
    #[serde(default, skip_serializing_if = "super::chronicle::Recent::is_empty")]
    pub recent: super::chronicle::Recent,
    /// The notice about production blocks outside their building was told.
    #[serde(default)]
    pub workstation_notice: bool,
    /// RAIDS: the schedule, difficulty, history and the raid under way.
    #[serde(default)]
    pub raids: super::raids::RaidState,
    /// PVP1: colony opt-in and server-observed activity timestamps.
    #[serde(default)]
    pub pvp: super::pvp::ColonyPvpState,
    /// #858: pacts, offers, deliveries and cargo pods.
    #[serde(default, skip_serializing_if = "super::comms::Comms::is_empty")]
    pub comms: super::comms::Comms,
    /// #849: production bills, highest priority first.
    #[serde(default, skip_serializing_if = "super::bills::BillBook::is_empty")]
    pub bills: super::bills::BillBook,
    /// RAIDS R4: the raiding groups' morale (B-downed).
    #[serde(default)]
    pub raid_ai: super::raid_ai::RaidAi,
    /// RAIDS R6: colonists carried off, waiting for ransom or rescue.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kidnapped: Vec<super::kidnap::KidnappedRecord>,
    // KIDNAP (begin)
    #[serde(default)]
    pub captive_clock: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub past: Vec<super::captivity::Past>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kin: Vec<super::kinship::Tie>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ruins: Vec<super::prison_camp::Ruins>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outpost_sites: Vec<super::prison_camp::OutpostSite>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rumour_carriers: Vec<super::rumour::RumourCarrier>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quests: Vec<super::captive_quests::CaptiveQuest>,
    #[serde(default, skip_serializing_if = "super::captive_quests::QuestState::is_empty")]
    pub quest_state: super::captive_quests::QuestState,
    /// #859: what the neighbours ask of the settlement.
    #[serde(default, skip_serializing_if = "super::quests::Board::is_new")]
    pub quest_board: super::quests::Board,
    #[serde(default)]
    pub last_birth_day: u64,
    #[serde(default)]
    pub social: super::social_days::SocialDays,
    // KIDNAP (end)
    /// FIRE-F1: the fires burning on this camp's ground.
    #[serde(default, skip_serializing_if = "super::fire::FireBook::is_empty")]
    pub fires: super::fire::FireBook,
    /// FILTH-FL1: the filthy cells on this camp's land.
    #[serde(default, skip_serializing_if = "super::filth::FilthIndex::is_empty")]
    pub filth: super::filth::FilthIndex,
    // REPAIR-RP1
    /// The building blocks the colony lost, shown as ghosts until rebuilt or cleared.
    #[serde(default, skip_serializing_if = "super::damage::DamageBook::is_empty")]
    pub damage: super::damage::DamageBook,
    // ---- ANIMALS
    /// The colony's number in animals' owner data; 0 until the adapter gives one.
    #[serde(default)]
    pub colony_id: u32,
    /// Tamed and marked animals.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub herd: Vec<super::animals::HerdAnimal>,
    /// Player-owned animals whose owner asked the colonists to slaughter them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub player_slaughter: Vec<super::animals::herd::SlaughterOrder>,
    /// Pen settings by pasture zone id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pens: BTreeMap<u32, super::animals::Pen>,
    /// Animals on colonists' leads and the gates held open for them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leads: Vec<super::animals::leading::Lead>,
    /// Feed in the troughs.
    #[serde(default, skip_serializing_if = "super::animals::hunger::Troughs::is_empty")]
    pub troughs: super::animals::hunger::Troughs,
    // VILLAGES-V2: infected colonists turning, roaming as zombies, or cured awaiting hire.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub infected: Vec<super::infected::Infected>,
    /// MOBS D1: the dead who stand up as mobs, and the days (plus one) of the last dusk warning and night roll.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub risen: Vec<super::mobs::risen::RisenRecord>,
    #[serde(default)]
    pub risen_warned: u64,
    #[serde(default)]
    pub risen_night: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cures: Vec<super::mobs::cure::Treatment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub golem_orders: Vec<super::mobs::GolemOrder>,
    #[serde(default, skip_serializing_if = "super::mobs::MobEventClock::is_empty")]
    pub mob_events: super::mobs::MobEventClock,
    #[serde(default, skip_serializing_if = "super::mobs::predator::FoxThefts::is_empty")]
    pub fox_thefts: super::mobs::predator::FoxThefts,
    #[serde(default)]
    pub pets: super::mobs::pets::PetState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dangers: Vec<super::mobs::Danger>,
    #[serde(default, skip_serializing_if = "super::mobs::illagers::IllagerState::is_empty")]
    pub illagers: super::mobs::illagers::IllagerState,
    /// MECHS: constructs stunned by a shock, or still adapted to the last one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shocked: Vec<super::mobs::constructs::Shocked>,
    /// #371: known bats and when each last left guano.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roosts: Vec<(u128, u64)>,
    // FACTIONS-EVO S2
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known: Vec<Known>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub infest_sites: Vec<super::infest::Site>,
    #[serde(default, skip_serializing_if = "super::infest::InfestState::is_empty")]
    pub infest: super::infest::InfestState,
    /// DEF (#851): traps, turrets, mortars and poppers.
    #[serde(default, skip_serializing_if = "super::defences::Defences::is_empty")]
    pub defences: super::defences::Defences,
    // W1-abandoned
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub owner_name: String,
    #[serde(default)]
    pub away_hours: u32,
    #[serde(default)]
    pub away_ticks: u32,
    #[serde(default)]
    pub fully_abandoned: bool,
    /// Pending escape edits survive a save, including while their owner rides.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub escape_repairs: BTreeMap<ColonistId, super::escape::Repair>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caravans: Vec<super::caravan::Caravan>,
    #[serde(default)]
    pub next_caravan_id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caravan_draft: Option<super::caravan::CaravanDraft>,
    /// The expedition report each player has open in the caravan window.
    #[serde(skip)]
    pub caravan_report: std::collections::BTreeMap<u128, super::caravan::CaravanId>,
    /// NET10: the colony's building terminals.
    #[serde(default, skip_serializing_if = "super::net_hub::NetHub::is_empty")]
    pub net: super::net_hub::NetHub,
    /// #854: the allowed areas, the panic switch and the home area.
    #[serde(default, skip_serializing_if = "super::areas::Areas::is_default")]
    pub areas: super::areas::Areas,
    /// #680: behaviour counters while `/foundry debug ai` has them on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<Box<super::ai_counters::AiCounters>>,
    /// ENDGAME (#863): the ark, its startup and the Victory Chronicle.
    #[serde(default)]
    pub endgame: super::endgame::Endgame,
    #[serde(skip)]
    pub rt: Runtime,
}

// FACTIONS-EVO S2 (begin)
pub const MAX_KNOWN: usize = 64;
pub use super::sites::SiteState as KnownState;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    pub key: super::sites::SiteKey,
    pub pos: [i32; 2],
    pub faction: u8,
    pub name: String,
    pub state: KnownState,
    pub seen_day: u64,
}

impl Default for Known {
    fn default() -> Self {
        Known {
            key: super::sites::SiteKey::Seed { set: 0, cx: 0, cz: 0 },
            pos: [0, 0],
            faction: 0,
            name: String::new(),
            state: KnownState::Inhabited,
            seen_day: 0,
        }
    }
}
// FACTIONS-EVO S2 (end)

/// A traveller: a skilled stranger who stays a while and joins for the gift it asks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Visitor {
    pub uuid: u128,
    pub name: String,
    pub arrived: u64,
    pub skill: Work,
    pub level: u32,
    pub wants: String,
    pub count: u32,
    #[serde(default)]
    pub passions: super::passions::Passions,
}

/// Ticks between travellers (a little over half a day) and how long one stays (a day).
pub const VISIT_EVERY: u64 = 14_000;
pub const VISIT_STAY: u64 = 24_000;

/// What travellers ask for, by how skilled they are.
const GIFTS: [(&str, u32); 6] = [
    ("minecraft:bread", 8),
    ("minecraft:wheat", 16),
    ("minecraft:iron_ingot", 4),
    ("minecraft:cooked_beef", 6),
    ("foundry_settlements:silver", 20),
    ("minecraft:gold_ingot", 3),
];

fn default_claim_radius() -> i32 {
    super::claims::CLAIM_RADIUS
}

impl Camp {
    pub fn new(owner: u128, name: &str, center: Pos) -> Camp {
        Camp {
            version: VERSION,
            treasury_in_emeralds: false,
            owner,
            name: name.to_owned(),
            style: None,
            center,
            hall: None,
            radius: 24,
            colonists: Vec::new(),
            zones: Vec::new(),
            colony_chests: Default::default(),
            orders: Vec::new(),
            meal_target: 8,
            loadouts: Default::default(),
            smoke: Vec::new(),
            gear_drops: Vec::new(),
            simple_work: false,
            default_colonist_med: super::medical_policy::MedicinePolicy::Smart,
            default_prisoner_med: super::medical_policy::default_prisoner_policy(),
            default_guest_med: super::medical_policy::MedicinePolicy::Smart,
            default_animal_med: super::medical_policy::default_animal_policy(),
            preventive_doses: false,
            tonic_policies: Default::default(),
            casks: Vec::new(),
            chronicle: Vec::new(),
            recent: Default::default(),
            workstation_notice: false,
            next_id: 1,
            workplaces: Vec::new(),
            machines: Vec::new(),
            memorials: Vec::new(),
            corpses: Vec::new(),
            revival_marks: Vec::new(),
            migrated_bodies: Vec::new(),
            next_corpse: 0,
            grave_spots: Default::default(),
            burials: Vec::new(),
            body_piles: Vec::new(),
            pending_drops: Vec::new(),
            bagged: Vec::new(),
            wardrobe: Vec::new(),
            limbo: Vec::new(),
            strip_before_bury: true,
            next_garment: 0,
            research: Research::default(),
            heating: Default::default(),
            freezer: Default::default(),
            ledger: Default::default(),
            stumps: Vec::new(),
            block_orders: Vec::new(),
            next_block_order_id: 1,
            wood: Default::default(),
            mining: Default::default(),
            mine_stops: Default::default(),
            mine_sites: Vec::new(),
            crafting: Default::default(),
            furnace_orders: Vec::new(),
            machine_runs: Vec::new(),
            craft_jobs: Vec::new(),
            asks: Default::default(),
            diet: Default::default(),
            needs: Default::default(),
            road_cable: Default::default(),
            members: Vec::new(),
            claim_radius: super::claims::CLAIM_RADIUS,
            permissions: super::permissions::Permissions::defaults(),
            clock: Default::default(),
            caps: BTreeMap::new(),
            story: Default::default(),
            endgame: Default::default(),
            response: Default::default(),
            wants: BTreeMap::new(),
            visitor: None,
            last_visit: 0,
            guilt: Vec::new(),
            jail_save: Default::default(),
            trade: super::traders::TradeState::default(),
            factions: Default::default(),
            studio: Default::default(),
            sewing: Default::default(),
            bills: Default::default(),
            looming: Default::default(),
            arcana: Default::default(),
            smithy: Default::default(),
            armour_orders: Default::default(),
            fabrication: Default::default(),
            butcher_bills: Default::default(),
            mind_rules: Default::default(),
            modules: Default::default(),
            raids: Default::default(),
            pvp: Default::default(),
            comms: Default::default(),
            raid_ai: Default::default(),
            kidnapped: Vec::new(),
            // KIDNAP (begin)
            captive_clock: 0,
            past: Vec::new(),
            kin: Vec::new(),
            ruins: Vec::new(),
            outpost_sites: Vec::new(),
            illagers: Default::default(),
            shocked: Vec::new(),
            rumour_carriers: Vec::new(),
            quests: Vec::new(),
            quest_state: Default::default(),
            quest_board: Default::default(),
            last_birth_day: 0,
            social: Default::default(),
            // KIDNAP (end)
            defences: Default::default(),
            fires: Default::default(),
            // REPAIR-RP1
            damage: Default::default(),
            filth: Default::default(),
            colony_id: 0,
            herd: Vec::new(),
            player_slaughter: Vec::new(),
            pens: BTreeMap::new(),
            leads: Vec::new(),
            troughs: Default::default(),
            infected: Vec::new(),
            risen: Vec::new(),
            risen_warned: 0,
            risen_night: 0,
            cures: Vec::new(),
            golem_orders: Vec::new(),
            mob_events: Default::default(),
            fox_thefts: Default::default(),
            pets: Default::default(),
            dangers: Vec::new(),
            roosts: Vec::new(),
            // FACTIONS-EVO S2
            known: Vec::new(),
            infest_sites: Vec::new(),
            infest: Default::default(),
            // W1-abandoned
            owner_name: String::new(),
            away_hours: 0,
            away_ticks: 0,
            fully_abandoned: false,
            escape_repairs: BTreeMap::new(),
            caravans: Vec::new(),
            next_caravan_id: 0,
            caravan_draft: None,
            caravan_report: Default::default(),
            net: Default::default(),
            areas: Default::default(),
            ai: None,
            rt: Runtime::default(),
        }
    }

    pub(crate) fn next(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// What other sites see of this one: where to deliver and what it lacks.
    pub fn export(&self) -> Option<Sister> {
        let stockpile = self.rt.stockpiles.iter().copied().min_by_key(|p| manhattan(*p, self.center))?;
        Some(Sister { name: self.name.clone(), stockpile, needs: self.rt.needs.clone(), planned: self.rt.planned_at })
    }

    /// How many colonists the camp may have now.
    pub fn cap(&self) -> usize {
        super::research_effects::cap(self)
    }

    /// Whether `player` may see and command this camp (ACCESS_HUTS: Friend and above).
    pub fn admits(&self, player: u128) -> bool {
        self.can(player, super::permissions::Action::AccessHuts)
    }

    /// Whether `player`'s rank in this colony allows `action`.
    pub fn can(&self, player: u128, action: super::permissions::Action) -> bool {
        if self.fully_abandoned && super::permissions::fully_abandoned_allows(action) {
            return true;
        }
        self.permissions.can(player, self.owner, action)
    }

    // FACTIONS-EVO S2 (begin)
    pub fn is_manager(&self, player: u128) -> bool {
        matches!(self.permissions.rank_of(player, self.owner), super::permissions::Rank::Owner | super::permissions::Rank::Officer)
    }

    pub fn remember_site(&mut self, entry: Known) -> bool {
        if let Some(existing) = self.known.iter_mut().find(|k| k.key == entry.key) {
            if *existing == entry {
                return false;
            }
            *existing = entry;
            return true;
        }
        self.known.push(entry);
        let origin = self.hall.unwrap_or(self.center);
        while self.known.len() > MAX_KNOWN {
            let drop_at = self
                .known
                .iter()
                .enumerate()
                .max_by_key(|(_, k)| {
                    let dx = i64::from(k.pos[0]) - i64::from(origin[0]);
                    let dz = i64::from(k.pos[1]) - i64::from(origin[2]);
                    (dx * dx + dz * dz, std::cmp::Reverse(k.seen_day))
                })
                .map(|(i, _)| i)
                .unwrap_or(0);
            self.known.remove(drop_at);
        }
        true
    }
    // FACTIONS-EVO S2 (end)

    /// Moves the legacy `members` into Officers (H2); a no-op on a current save.
    pub fn migrate_permissions(&mut self) {
        let members = std::mem::take(&mut self.members);
        self.permissions.migrate(&members);
    }

    /// Gives people from older saves the passions and the past they lack.
    pub fn migrate_people(&mut self) {
        if let Some(v) = self.visitor.as_mut() {
            v.passions.ensure_rolled(v.uuid);
        }
        for c in self.everyone_mut() {
            c.passions.ensure_rolled(c.uuid);
            c.migrate_story();
        }
    }

    /// Whether a traveller should arrive now: room in the camp, someone living there, nobody visiting,
    /// and enough time since the last one.
    pub fn visit_due(&self, now: u64) -> bool {
        self.visitor.is_none()
            && !self.colonists.is_empty()
            && self.colonists.len() < self.cap()
            && (self.rt.visit_now || now >= self.last_visit + VISIT_EVERY)
    }

    /// A traveller arrived (the adapter spawned it): its skill and its price follow from its UUID.
    pub fn visitor_arrived(&mut self, uuid: u128, name: &str, now: u64) -> &Visitor {
        let skill = Work::ALL[(uuid % super::WORKS as u128) as usize];
        let level = 2 + ((uuid >> 8) % 4) as u32;
        let (item, n) = GIFTS[(((uuid >> 16) as usize) + level as usize) % GIFTS.len()];
        self.last_visit = now;
        self.rt.visit_now = false;
        self.visitor.insert(Visitor { uuid, name: name.to_owned(), arrived: now, skill, level, wants: item.to_owned(), count: n, passions: super::passions::Passions::roll(uuid) })
    }

    /// The traveller's stay ended: it leaves (the adapter removes its entity).
    pub fn visitor_leaves(&mut self, now: u64) -> Option<Visitor> {
        if self.visitor.as_ref().is_some_and(|v| now >= v.arrived + VISIT_STAY || now < v.arrived) {
            self.last_visit = now;
            return self.visitor.take();
        }
        None
    }

    /// The player gave the traveller its gift: it joins with its skill.
    pub fn welcome(&mut self, now: u64) -> Option<ColonistId> {
        let v = self.visitor.clone()?;
        let id = self.recruit(v.uuid, &v.name, now)?;
        self.visitor = None;
        self.last_visit = now;
        let i = self.index(id)?;
        let c = &mut self.colonists[i];
        c.begin_offering(v.skill, v.level);
        if v.passions.rolled {
            c.passions = v.passions;
        }
        c.memory.record(now, EventKind::Welcomed);
        self.bring_conditions(i);
        Some(id)
    }

    /// Adds a colonist for an entity the adapter spawned. `None` at the cap.
    pub fn recruit(&mut self, uuid: u128, name: &str, now: u64) -> Option<ColonistId> {
        // Prisoners (RC1) are not part of the camp's population.
        if self.colonists.iter().filter(|c| c.prisoner.is_none()).count() >= self.cap() {
            return None;
        }
        let id = self.enlist(uuid, name, now);
        let seed = self.seed();
        super::kinship::on_join(self, id, seed, now);
        Some(id)
    }

    /// Adds a colonist without checking the cap (a prisoner, or a recruit the cap already allowed).
    pub(crate) fn enlist(&mut self, uuid: u128, name: &str, now: u64) -> ColonistId {
        let id = ColonistId(self.next());
        let mut memory = Memory::default();
        memory.record(now, EventKind::Joined);
        self.colonists.push(Colonist {
            id,
            uuid,
            name: name.to_owned(),
            priorities: Priorities::starting(),
            hunger: FULL,
            saturation: 0.0,
            rest: FULL,
            xp: Xp::default(),
            title_progress: Default::default(),
            bed: None,
            order: None,
            response: None,
            drafted: false,
            draft_order: None,
            hired: None,
            workplace: None,
            traits: Trait::pick(uuid),
            passions: super::passions::Passions::roll(uuid),
            fading: Default::default(),
            backstory: Default::default(),
            disabled_work: 0,
            perks: Vec::new(),
            memory,
            journal: Default::default(),
            mentorship: None,
            bonds: Bonds::default(),
            intent: None,
            queue: Vec::new(),
            joined: now,
            birth_day: None,
            task: None,
            status: idle(),
            asleep: false,
            health: None,
            mood: 0,
            last_work: None,
            recreation: Default::default(),
            stripped: false,
            sick: false,
            sickbed: None,
            apparel: super::apparel::Apparel::starting(),
            outfit: Default::default(),
            medicine_policy: self.default_colonist_med,
            medicine_follows: true,
            prisoner: None,
            leaving: None,
            duty: None,
            mind: Default::default(),
            inspiration: None,
            tonics: Default::default(),
            utility: None,
            gear_choice: Default::default(),
            thoughts: Default::default(),
            room_mood: Default::default(),
            body: Default::default(),
            body_rng: super::body::Rng::new(uuid as u64 ^ BODY_RNG_UNSEEDED),
            ops: Vec::new(),
            exposure: Default::default(),
            ash_sickness: 0.0,
            hunger_effect: None,
            poison: None,
            meal_log: Default::default(),
            hand: None,
            burning: None,
            bitten: None,
            // KIDNAP (begin)
            look_uuid: None,
            sleeper: None,
            child_until: None,
            // KIDNAP (end)
            last_slept: now,
            carried_light: 0,
            carried_light_kind: None,
            carried_light_item: None,
            on_caravan: None,
            day_plan: Default::default(),
            area: None,
        });
        if let Some(c) = self.colonists.last_mut() {
            c.begin_with(super::backstories::Backstory::of(uuid, None));
        }
        self.bring_conditions(self.colonists.len() - 1);
        id
    }

    fn body_lives(&self, c: &Colonist) -> bool {
        !self.rt.body_dead.contains(&c.id) && !c.body.slain && !c.body.is_dead()
    }

    /// Whether the colonist entity `uuid` is one whose death its body decides.
    pub(crate) fn protects(&self, uuid: u128) -> bool {
        self.colonists.iter().any(|c| c.uuid == uuid && self.body_lives(c))
    }

    /// Removes a colonist (dismissal), releasing everything it held.
    pub fn remove(&mut self, id: ColonistId) {
        if let Some(i) = self.index(id) {
            self.abort(i);
            self.colonists.remove(i);
            self.rt.carry.remove(&id);
            for c in &mut self.colonists {
                if c.mentorship.is_some_and(|p| p.mentor == id) {
                    c.mentorship = None;
                }
            }
            self.rt.escape.repair_dirty |= self.escape_repairs.remove(&id).is_some();
        }
    }

    /// One who leaves takes its own gear; the colony's goods stay where it stood.
    pub(crate) fn leave_goods(&mut self, i: usize, w: &mut dyn World) {
        let c = &self.colonists[i];
        let (id, hired, guard, name) = (c.id, c.hired, c.guards(), c.name.clone());
        let Some(at) = w.colonist_pos(id).map(block_of) else { return };
        for (item, n) in keepable(&w.cargo(id), hired, guard) {
            match w.drop_cargo(id, at, &item, n) {
                Ok(dropped) if dropped > 0 => self.note_far_drop(at),
                Ok(_) => {}
                Err(reason) => log::warn!("foundry: {}: {name} left with {n} {item}: {reason:?}", self.name),
            }
        }
    }

    /// A colonist died: the camp remembers them, the others mourn, and they leave the roster.
    /// What it wore stays on the corpse, tainted. Returns the corpse's id.
    pub fn died(&mut self, id: ColonistId, cause: &str, at: Pos, now: u64) -> Option<u32> {
        let i = self.index(id)?;
        self.pvp.note_death(id);
        let cause = match self.rt.death_causes.remove(&id) {
            Some(known) if crate::core::short(cause) == "generic_kill" => known,
            _ => cause,
        };
        self.raid_lost(id);
        self.drop_gear(i, at);
        if let Some(p) = self.colonists[i].prisoner.clone() {
            // A prisoner's death leaves no memorial (the prison has already dealt with it), but a corpse.
            let look = super::corpses::appearance_of_colonist(&self.colonists[i], "none", self.colonists[i].look_id());
            let name = self.colonists[i].name.clone();
            let apparel = self.colonists[i].apparel.strip_corpse();
            self.remove(id);
            let body = self.add_corpse(name, super::corpses::Origin::Prisoner, true, p.faction, at, now);
            self.set_corpse_look(body, look);
            self.set_corpse_person(body, id.0);
            self.dress_corpse(body, apparel);
            self.defer_filth(at, super::filth::Kind::Blood, 3);
            return Some(body);
        }
        // Capture look before stripping apparel so job outfit and missing limbs reflect death state.
        let trade = Self::trade(&self.colonists[i]).map_or("none", |w| w.name());
        let look = super::corpses::appearance_of_colonist(&self.colonists[i], trade, self.colonists[i].look_id());
        // Death takes what can come off, tainting the garments; the underwear stays on the body.
        let apparel = self.colonists[i].apparel.strip_corpse();
        self.colonists[i].apparel.strip();
        let peer_bonds: Vec<(u32, i32)> = self
            .colonists
            .iter()
            .filter(|o| o.id != id)
            .filter_map(|o| o.bonds.colonists.get(&id.0).copied().map(|s| (o.id.0, s)))
            .collect();
        let mut snap_colonist = self.colonists[i].clone();
        snap_colonist.task = None;
        snap_colonist.status = Line::default();
        snap_colonist.duty = None;
        snap_colonist.asleep = false;
        snap_colonist.health = None;
        snap_colonist.mood = 0;
        snap_colonist.last_work = None;
        snap_colonist.sick = false;
        snap_colonist.sickbed = None;
        let lover = super::kinship::lover_of(&self.kin, id).map(|l| l.0);
        let snapshot = super::revival::DeadColonist { colonist: Box::new(snap_colonist), peer_bonds, lover };
        let c = &self.colonists[i];
        let remembered: Vec<String> = c.memory.recent.iter().rev().take(5).map(|e| e.kind.describe().to_english()).collect();
        self.memorials.push(Memorial {
            name: c.name.clone(),
            died: now,
            at,
            cause: cause.to_owned(),
            level: c.level(),
            profession: c.hired,
            remembered,
            apparel: c.apparel.clone(),
            buried: None,
            revived: None,
            funeral: false,
        });
        let name = c.name.clone();
        // B-4: every route of death ends here, so the mourning is applied once, here.
        self.on_colonist_died(id, at, now);
        super::kinship::on_death(self, id);
        let body = self.add_corpse(name.clone(), super::corpses::Origin::Colonist, true, None, at, now);
        self.set_corpse_look(body, look);
        self.set_corpse_person(body, id.0);
        self.set_corpse_snapshot(body, snapshot);
        self.dress_corpse(body, apparel);
        self.defer_filth(at, super::filth::Kind::Blood, 3);
        for o in self.colonists.iter_mut().filter(|o| o.id != id) {
            o.memory.record(now, EventKind::SawDeath { name: name.clone() });
            o.bonds.colonists.remove(&id.0);
        }
        self.remove(id);
        Some(body)
    }

    fn dress_corpse(&mut self, corpse: u32, apparel: Vec<super::garments::Garment>) {
        if let Some(c) = self.corpses.iter_mut().find(|c| c.id == corpse) {
            c.apparel = apparel;
        }
    }

    /// A colonist was hurt by a player (`player`) or a creature (`by` = type id, or the damage type with no attacker) for `amount`.
    pub fn attacked(&mut self, id: ColonistId, by: &str, player: Option<u128>, amount: f32, now: u64) {
        let Some(i) = self.index(id) else { return };
        let c = &mut self.colonists[i];
        c.memory.record(now, EventKind::Attacked { by: by.to_owned() });
        if let Some(p) = player {
            c.bonds.adjust_player(p, -15);
        }
        super::infected::bite(c, by, amount, now);
        self.note_hit(id, by, now);
    }

    /// A player gave a colonist something (it is in the colonist's cargo already).
    pub fn gifted(&mut self, id: ColonistId, player: u128, item: &str, now: u64) {
        let Some(i) = self.index(id) else { return };
        let c = &mut self.colonists[i];
        let hungry_food = nutrition(item).is_some() && c.hunger < 60.0;
        c.bonds.adjust_player(player, if hungry_food { 10 } else { 5 });
        c.memory.record(now, EventKind::Gift { from: player, item: item.to_owned() });
    }

    pub fn index(&self, id: ColonistId) -> Option<usize> {
        self.colonists.iter().position(|c| c.id == id)
    }

    pub fn by_uuid(&self, uuid: u128) -> Option<ColonistId> {
        self.colonists.iter().find(|c| c.uuid == uuid).map(|c| c.id)
    }

    pub fn by_name(&self, name: &str) -> Option<ColonistId> {
        // Commands take a single word, so captives named "Pillager 6" are typed as "Pillager_6".
        let spaced = name.replace('_', " ");
        self.colonists.iter().find(|c| c.name.eq_ignore_ascii_case(name) || c.name.eq_ignore_ascii_case(&spaced)).map(|c| c.id)
    }

    pub fn add_zone(&mut self, kind: ZoneKind, a: Pos, b: Pos) -> Result<u32, Line> {
        let probe = Zone::new(0, kind, a, b);
        if probe.volume() > MAX_ZONE_VOLUME {
            return Err(line!("error.foundry_settlements.zone_too_big", "zones hold at most %s blocks; this one has %s", MAX_ZONE_VOLUME, probe.volume()));
        }
        let id = self.next();
        self.zones.push(Zone::new(id, kind, a, b));
        self.rt.last_plan = None;
        Ok(id)
    }

    pub fn remove_zone(&mut self, id: u32) -> bool {
        let before = self.zones.len();
        self.zones.retain(|z| z.id != id);
        self.rt.last_plan = None;
        before != self.zones.len()
    }

    /// Places a build order. Refused in a restricted zone, and for stone huts before Masonry.
    pub fn add_order(&mut self, blueprint: Blueprint, origin: Pos, rot: u8, staging: Option<Pos>) -> Result<u32, Line> {
        self.place_order(blueprint, origin, rot, staging, &[], None)
    }

    /// Places a build order whose plot covers every one of `levels` (the hut's later levels) at the same
    /// origin and rotation, so upgrades never run into a neighbour. Refused where the plot overlaps
    /// another order's plot, except the workplace `upgrading` (its own earlier levels).
    pub fn place_order(&mut self, mut blueprint: Blueprint, origin: Pos, rot: u8, staging: Option<Pos>, levels: &[Blueprint], upgrading: Option<u32>) -> Result<u32, Line> {
        self.fit_terminal(&mut blueprint, origin, rot % 4);
        self.place_order_as_is(blueprint, origin, rot, staging, levels, upgrading)
    }

    /// [`Camp::place_order`] with the blueprint's parts left as they are (a removal takes what stands).
    pub(super) fn place_order_as_is(&mut self, blueprint: Blueprint, origin: Pos, rot: u8, staging: Option<Pos>, levels: &[Blueprint], upgrading: Option<u32>) -> Result<u32, Line> {
        // Installed mods' blocks where a hut's tier calls for them; vanilla otherwise.
        let blueprint = blueprint.with_mods(|id| self.rt.mods.iter().any(|m| m == id));
        if let Some((_, tier)) = blueprint.workplace() {
            if tier >= 3 && !self.research.has("Masonry") {
                return Err(line!("error.foundry_settlements.needs_masonry", "tier 3 and up need the Masonry research"));
            }
        }
        // H2: research gates huts and their levels.
        if let Some((building, level)) = blueprint.name.rsplit_once("_hut_").and_then(|(b, l)| Some((b, l.parse::<u8>().ok()?))) {
            super::modules::gate(self, building, level)?;
        }
        if blueprint.parts.iter().any(|p| p.block == super::rf_converter::RF_CONVERTER_BLOCK) {
            super::research_effects::converter_gate(self)?;
        }
        let mut order = BuildOrder {
            id: 0,
            blueprint,
            origin,
            rot: rot % 4,
            staging,
            urgent: false,
            done: false,
            clear: false,
            builders: Vec::new(),
            reserve: None,
            stage: Default::default(),
            kind: Default::default(),
            priority: 0,
            claimed_by: None,
            claimed_hut: None,
            ghosts: false,
            clear_total: 0,
            fill_total: 0,
        };
        for (i, part) in order.blueprint.parts.iter().enumerate() {
            let p = order.part_pos(i);
            if self.restricted(p) {
                return Err(line!("error.foundry_settlements.overlaps_restricted", "the blueprint overlaps a restricted zone at %s", super::line::coords_list(p)));
            }
            let turn = part.facing.map(|f| (f + order.rot) % 4);
            for (other, _, _) in blueprint::companions(&part.block, p, turn) {
                if self.restricted(other) {
                    return Err(line!("error.foundry_settlements.overlaps_restricted", "the blueprint overlaps a restricted zone at %s", super::line::coords_list(other)));
                }
            }
        }
        let mut plot = order.bounds();
        for level in levels {
            let probe = BuildOrder { blueprint: level.clone(), ..order.clone() };
            if !level.parts.is_empty() {
                plot = union(plot, probe.bounds());
            }
        }
        if !levels.is_empty() {
            if let Some(&p) = super::mine_shaft::shaft_cells(&order.blueprint, origin, order.rot).iter().find(|&&p| self.restricted(p)) {
                return Err(line!("error.foundry_settlements.overlaps_restricted", "the blueprint overlaps a restricted zone at %s", super::line::coords_list(p)));
            }
            plot = super::mine_shaft::with_shaft(&order.blueprint, origin, order.rot, plot);
            order.reserve = Some(plot);
        }
        // The workplace being upgraded keeps its own ground: its orders sit at its origin.
        let own = upgrading.and_then(|id| self.workplaces.iter().find(|p| p.id == id)).map(|p| (p.origin, p.work));
        // REPAIR-RP4: a repair order holds no ground of its own.
        for other in self.orders.iter().filter(|o| !o.ghosts) {
            if let Some((at, work)) = own {
                if other.origin == at && other.blueprint.workplace().map(|w| w.0) == Some(work) {
                    continue;
                }
            }
            // An upgrade or repair is only held to plots: its ground was taken when the hut was placed.
            let taken = match upgrading {
                None => other.held().any(|held| overlaps(plot, held)),
                Some(_) => overlaps(plot, other.plot()),
            };
            if taken {
                return Err(line!(
                    "error.foundry_settlements.overlaps_building",
                    "the building (with room for its upgrades) overlaps %s's plot (order #%s)",
                    other.blueprint.name.replace('_', " "),
                    other.id
                ));
            }
        }
        let id = self.next();
        self.orders.push(BuildOrder { id, ..order });
        self.rt.last_plan = None;
        Ok(id)
    }

    pub fn restricted(&self, p: Pos) -> bool {
        self.zones.iter().any(|z| z.kind == ZoneKind::Restricted && z.contains(p)) || super::mobs::in_danger(self, p)
    }

    /// The trade a colonist is seen in: its hired work, else the one work it puts first (priority 1).
    pub fn trade(c: &Colonist) -> Option<Work> {
        c.hired.or_else(|| {
            // Firefighting starts at 1 for everyone (as in the colony sim), so it names no trade.
            let first: Vec<Work> = Work::ALL.into_iter().filter(|w| *w != Work::Firefight && c.priorities.get(*w) == Some(1)).collect();
            (first.len() == 1).then(|| first[0])
        })
    }

    /// Hires a colonist into the workplace of `work` with room (its priority for that work becomes 1).
    pub fn hire(&mut self, id: ColonistId, work: Work) -> Result<u32, Line> {
        let i = self.index(id).ok_or_else(|| line!("error.foundry_settlements.no_such_colonist", "no such colonist"))?;
        if self.colonists[i].child_until.is_some() {
            return Err(line!(
                "error.foundry_settlements.child_cannot_hire",
                "%s is a child and cannot take a job.",
                self.colonists[i].name.clone()
            ));
        }
        if let Some(why) = self.colonists[i].refusal(work) {
            return Err(why);
        }
        let wp = if work.has_hut() {
            Some(
                self.workplaces
                    .iter()
                    .filter(|p| p.work == work && !super::quarry::closed(self, p.id))
                    .find(|p| {
                        let staff = self.colonists.iter().filter(|c| c.workplace == Some(p.id) && c.id != id).count();
                        staff < blueprint::workers(p.tier)
                    })
                    .map(|p| p.id)
                    .ok_or_else(|| line!("error.foundry_settlements.no_hut_room", "no %s hut with room; build a %s_hut first", work.title_line(), work.name()))?,
            )
        } else {
            None
        };
        let c = &mut self.colonists[i];
        if let Some(old) = c.hired {
            if old != work && c.priorities.get(old) == Some(1) {
                c.priorities.set(old, 3);
            }
        }
        c.hired = Some(work);
        c.workplace = wp;
        c.priorities.set(work, 1);
        Ok(wp.unwrap_or(0))
    }

    /// Hires a colonist into one workplace (the hut menu's Hire), if it has room.
    pub fn hire_at(&mut self, id: ColonistId, workplace: u32) -> Result<(), Line> {
        let wp = self.workplaces.iter().find(|p| p.id == workplace).cloned().ok_or_else(|| line!("error.foundry_settlements.no_such_workplace", "no such workplace"))?;
        if super::quarry::closed(self, wp.id) {
            return Err(line!("error.foundry_settlements.quarry_closed", "the quarry is closed"));
        }
        let staff = self.colonists.iter().filter(|c| c.workplace == Some(wp.id) && c.id != id).count();
        if staff >= blueprint::workers(wp.tier) {
            return Err(line!("error.foundry_settlements.hut_full", "the hut has room for %s workers", blueprint::workers(wp.tier)));
        }
        let i = self.index(id).ok_or_else(|| line!("error.foundry_settlements.no_such_colonist", "no such colonist"))?;
        if self.colonists[i].child_until.is_some() {
            return Err(line!(
                "error.foundry_settlements.child_cannot_hire",
                "%s is a child and cannot take a job.",
                self.colonists[i].name.clone()
            ));
        }
        if let Some(why) = self.colonists[i].refusal(wp.work) {
            return Err(why);
        }
        let c = &mut self.colonists[i];
        if let Some(old) = c.hired {
            if old != wp.work && c.priorities.get(old) == Some(1) {
                c.priorities.set(old, 3);
            }
        }
        c.hired = Some(wp.work);
        c.workplace = Some(wp.id);
        c.priorities.set(wp.work, 1);
        Ok(())
    }

    pub fn fire(&mut self, id: ColonistId) -> bool {
        let Some(i) = self.index(id) else { return false };
        let c = &mut self.colonists[i];
        if let Some(w) = c.hired.take() {
            c.priorities.set(w, 3);
        }
        c.workplace = None;
        true
    }

    /// Orders the next tier of a workplace, built over the old hut (blocks the new one lacks are cleared).
    /// `styled` gives a style's building for (style, building id, level) where the adapter has one.
    pub fn upgrade(&mut self, workplace: u32, staging: Option<Pos>, styled: impl Fn(&str, &str, u8) -> Option<Blueprint>) -> Result<u32, Line> {
        let wp = self.workplaces.iter().find(|p| p.id == workplace).cloned().ok_or_else(|| line!("error.foundry_settlements.no_such_workplace", "no such workplace"))?;
        if wp.upgrading.is_some() {
            return Err(line!("error.foundry_settlements.already_upgrading", "already being upgraded"));
        }
        if wp.tier >= blueprint::MAX_TIER {
            return Err(line!("error.foundry_settlements.highest_tier", "already at the highest tier"));
        }
        if super::quarry::is_quarry(wp.building_id()) {
            return Err(super::quarry::no_upgrade());
        }
        // The same style's next level (MineColonies' levels share their hut block, so they line up),
        // else Foundry's own hut.
        let bp = wp.style.as_deref().and_then(|s| styled(s, wp.building_id(), wp.tier + 1)).unwrap_or_else(|| blueprint::hut(wp.work, wp.tier + 1));
        let id = self.place_order(bp, wp.origin, wp.rot, staging, &[], Some(workplace))?;
        self.drop_ghost_order(wp.origin);
        if let Some(o) = self.orders.iter_mut().find(|o| o.id == id) {
            o.clear = true;
            o.kind = super::construction::Kind::Upgrade;
        }
        if let Some(p) = self.workplaces.iter_mut().find(|p| p.id == workplace) {
            p.upgrading = Some(id);
        }
        Ok(id)
    }

    /// Registers a machine for operators (unauthorized until the player authorizes it).
    pub fn add_machine(&mut self, at: Pos, input: &str, input_face: Face, output: &str, output_face: Face, tool: Option<String>) -> u32 {
        let id = self.next();
        self.machines.push(Machine {
            id,
            at,
            input: input.to_owned(),
            input_face,
            output: output.to_owned(),
            output_face,
            tool,
            authorized: false,
        });
        self.rt.last_plan = None;
        id
    }

    /// Releases everything colonist `i` holds and drops its task.
    pub(crate) fn abort(&mut self, i: usize) {
        self.cancel_draw(self.colonists[i].uuid);
        if let Some(task) = self.colonists[i].task.take() {
            if let TaskKind::Job(key) = &task.kind {
                if self.rt.rules.task_queue && !task.reserved.is_empty()
                    && matches!(key, JobKey::Place { .. } | JobKey::Fill { .. } | JobKey::Deliver { .. }) {
                    self.rt.replan = true;
                }
                // RAIDS R5: a guard doubling up on a fight leaves the claim with its holder.
                if !matches!(key, JobKey::Defend { .. }) || self.rt.claims.get(key) == Some(&self.colonists[i].id) {
                    self.rt.claims.remove(key);
                }
                if let JobKey::Bury { corpse, .. } | JobKey::Undertake { corpse, .. } = key {
                    self.drop_corpse(*corpse);
                }
            }
            for key in &task.extra {
                self.rt.claims.remove(key);
            }
            for (pos, item, n) in task.reserved {
                self.unreserve(pos, &item, n);
            }
        }
    }

    pub(crate) fn reserve(&mut self, pos: Pos, item: &str, n: u32) {
        let pos = self.pool(pos);
        *self.rt.reserved.entry((pos, item.to_owned())).or_default() += n;
    }

    pub(crate) fn unreserve(&mut self, pos: Pos, item: &str, n: u32) {
        let mut left = n;
        // A terminal taken away since the reservation was made: the rest is the network's.
        for at in [self.pool(pos), super::net_stock::POOL] {
            let key = (at, item.to_owned());
            if let Some(r) = self.rt.reserved.get_mut(&key) {
                let off = left.min(*r);
                *r -= off;
                left -= off;
                if *r == 0 {
                    self.rt.reserved.remove(&key);
                }
            }
            if left == 0 {
                break;
            }
        }
    }

    pub(crate) fn may_use_colony_chest(&self, w: &dyn World, p: Pos) -> bool {
        let claim = super::claims::Claim::of(self);
        let members = w.storage_members(p);
        !members.is_empty() && members.iter().all(|&part| {
            self.colony_chests.may_use(part, w.is_colony_storage(part), &claim, w.foreign_claim(part, claim.heart()))
        })
    }

    pub(crate) fn supply_containers(&self, w: &dyn World) -> Vec<Pos> {
        let mut result = Vec::new();
        let mut used = std::collections::BTreeSet::new();
        for &p in self.rt.stockpiles.iter().chain(self.colony_chests.known.iter()) {
            let is_storage = w.is_colony_storage(p);
            if is_storage && !self.may_use_colony_chest(w, p) { continue; }
            if !self.rt.stockpiles.contains(&p) && (self.is_open_staging(p) || self.machines.iter().any(|m| m.at == p) || self.rt.stations.contains(&p) || self.rt.smelters.contains(&p) || self.workplaces.iter().any(|wp| wp.station == p)) { continue; }
            if !is_storage && !self.rt.stockpiles.contains(&p) { continue; }
            let members = if is_storage { w.storage_members(p) } else { vec![p] };
            if members.iter().any(|part| used.contains(part)) { continue; }
            used.extend(members);
            result.push(p);
        }
        result.extend(self.net_access());
        result
    }

    /// Whether an unfinished order still collects its materials in the container at `p`.
    pub(crate) fn is_open_staging(&self, p: Pos) -> bool {
        self.orders.iter().any(|o| !o.done && o.staging == Some(p))
    }

    /// What colonists may eat from: the stock, and open staging chests inside a stockpile zone.
    pub(crate) fn food_supply_containers(&self, w: &dyn World) -> Vec<Pos> {
        let mut all = self.supply_containers(w);
        for p in self.orders.iter().filter(|o| !o.done).filter_map(|o| o.staging) {
            let zoned = self.zones.iter().any(|z| z.kind == ZoneKind::Stockpile && z.contains(p));
            if zoned && !all.contains(&p) && w.container(p).is_some() && (!w.is_colony_storage(p) || self.may_use_colony_chest(w, p)) {
                all.push(p);
            }
        }
        all.into_iter().filter(|p| {
            !self.machines.iter().any(|m| m.at == *p) && !self.rt.stations.contains(p) && !self.rt.smelters.contains(p)
        }).collect()
    }
    pub(crate) fn supply_take_stage(&self, w: &dyn World, from: Pos, item: String, count: u32) -> Stage {
        self.take_stage(w, from, item, count, false)
    }
    fn take_stage(&self, w: &dyn World, from: Pos, item: String, count: u32, plain: bool) -> Stage {
        let mut stage = Stage::new(from, Action::Take { from, face: Face::Up, item, count, plain });
        stage.colony_chest = w.is_colony_storage(from) && (self.rt.stockpiles.contains(&from) || (!self.is_open_staging(from) && !self.machines.iter().any(|m| m.at == from) && !self.rt.stations.contains(&from) && !self.rt.smelters.contains(&from) && !self.workplaces.iter().any(|wp| wp.station == from)));
        stage
    }
    /// Unreserved count of `item` in the container at `pos`.
    pub(crate) fn available(&self, w: &dyn World, pos: Pos, item: &str) -> u32 {
        self.available_for_order(w, pos, item, None)
    }

    pub(crate) fn available_for_order(&self, w: &dyn World, pos: Pos, item: &str, order: Option<u32>) -> u32 {
        self.unreserved_at(pos, item, order, || self.held(w, pos, item))
    }

    /// Whether some of the `have` `item` at `pos` is held by no build or craft order; task claims do not count.
    pub(crate) fn unordered_at(&self, pos: Pos, item: &str, have: u32) -> bool {
        let at = self.pool(pos);
        have > self.rt.build_supply.reserved_at(at, item).saturating_add(self.craft_held_at(at, item))
    }

    pub(crate) fn unreserved_at(&self, pos: Pos, item: &str, order: Option<u32>, count: impl FnOnce() -> u32) -> u32 {
        // TS3: ice inside an ice box is its fuel, not stock.
        if self.is_ice_stock(pos, item) {
            return 0;
        }
        let have = count();
        let at = self.pool(pos);
        let task_res = self.rt.reserved.get(&(at, item.to_owned())).copied().unwrap_or(0);
        let order_res = match order {
            Some(id) => self.rt.build_supply.reserved_by_others(id, at, item),
            None => self.rt.build_supply.reserved_at(at, item),
        };
        have.saturating_sub(task_res.saturating_add(order_res).saturating_add(self.craft_held_at(at, item)))
    }

    /// Unreserved stacks without component changes; reservations are by item id, so they count against these first.
    pub(crate) fn available_plain(&self, w: &dyn World, pos: Pos, item: &str) -> u32 {
        // The network lists plain stacks only.
        if self.is_terminal(pos) {
            return self.available(w, pos, item);
        }
        let of = |c: Option<Counts>| c.and_then(|c| c.get(item).copied()).unwrap_or(0);
        let reserved = of(w.container(pos)).saturating_sub(self.available(w, pos, item));
        of(w.plain_container(pos)).saturating_sub(reserved)
    }

    /// Unreserved damaged stacks; reservations are by item id, so they count against the whole ones first.
    pub(crate) fn available_worn(&self, w: &dyn World, pos: Pos, item: &str) -> u32 {
        let worn = w.worn_container(pos).and_then(|c| c.get(item).copied()).unwrap_or(0);
        worn.min(self.available(w, pos, item))
    }

    /// `fetch` for one damaged piece.
    pub(crate) fn fetch_worn(&self, w: &dyn World, who: ColonistId, item: &str, near: Pos, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>) -> Result<(), Reason> {
        if w.worn_cargo(who, item) > 0 {
            return Ok(());
        }
        let (src, _) = self.nearest_source(w, near, &[], item, |p| self.available_worn(w, p, item)).ok_or_else(|| Reason::WaitingFor(item.to_owned()))?;
        let mut stage = self.take_stage(w, src, item.to_owned(), 1, false);
        stage.action = Action::TakeWorn { from: src, item: item.to_owned() };
        stages.push(stage);
        reserved.push((src, item.to_owned(), 1));
        Ok(())
    }

    /// The nearest stockpile container (to `near`) with unreserved `item`, and how many.
    pub(crate) fn source(&self, w: &dyn World, item: &str, near: Pos, extra: &[Pos]) -> Option<(Pos, u32)> {
        self.nearest_source(w, near, extra, item, |p| self.available(w, p, item))
    }

    fn nearest_source(&self, w: &dyn World, near: Pos, extra: &[Pos], item: &str, count: impl Fn(Pos) -> u32) -> Option<(Pos, u32)> {
        self.ranked_source(w, near, extra, item, count, |_| 0)
    }

    /// `nearest_source`, but the highest `rank` wins over distance.
    pub(crate) fn ranked_source(&self, w: &dyn World, near: Pos, extra: &[Pos], item: &str, count: impl Fn(Pos) -> u32, rank: impl Fn(Pos) -> u32) -> Option<(Pos, u32)> {
        let terminals = self.source_terminals();
        extra.iter().chain(self.rt.stockpiles.iter()).chain(terminals.iter())
            .filter(|&&p| !self.rt.stockpiles.contains(&p) || !w.is_colony_storage(p) || self.may_use_colony_chest(w, p))
            .filter_map(|&p| { let n = count(p); (n > 0).then_some((p, n)) })
            .filter(|&(p, _)| self.takeable(p, item))
            .min_by_key(|(p, _)| (std::cmp::Reverse(rank(*p)), !self.is_terminal(*p), manhattan(*p, near)))
    }

    /// `fetch` for stacks without component changes (a banner nobody has patterned or named).
    pub(crate) fn fetch_plain(&self, w: &dyn World, who: ColonistId, item: &str, n: u32, near: Pos, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>) -> Result<(), Reason> {
        let have = w.plain_cargo(who, item);
        if have >= n {
            return Ok(());
        }
        let need = n - have;
        let waiting = || Reason::WaitingFor(item.to_owned());
        let (src, avail) = self.nearest_source(w, near, &[], item, |p| self.available_plain(w, p, item)).ok_or_else(waiting)?;
        let already: u32 = reserved.iter().filter(|r| r.0 == src && r.1 == item).map(|r| r.2).sum();
        if avail.saturating_sub(already) < need {
            return Err(waiting());
        }
        stages.push(self.take_stage(w, src, item.to_owned(), need, true));
        reserved.push((src, item.to_owned(), need));
        Ok(())
    }

    pub(crate) fn source_for_order(&self, w: &dyn World, item: &str, near: Pos, extra: &[Pos], order: Option<u32>) -> Option<(Pos, u32)> {
        let stock = self.supply_containers(w);
        extra
            .iter()
            .chain(stock.iter())
            .filter_map(|&p| {
                let n = self.available_for_order(w, p, item, order);
                (n > 0).then_some((p, n))
            })
            .filter(|&(p, _)| self.takeable(p, item))
            .min_by_key(|(p, _)| (!self.is_terminal(*p), manhattan(*p, near)))
    }

    /// The best unreserved item matching `pred` in any stockpile or colony chest, the nearest of equals.
    pub(crate) fn source_where(&self, w: &dyn World, near: Pos, pred: impl Fn(&str) -> bool) -> Option<(Pos, String)> {
        self.source_ranked_in(w, self.supply_containers(w), near, |_, k| pred(k).then(|| gear_rank(k))).map(|(p, k, _)| (p, k))
    }

    /// The unreserved stockpile item `rank` puts highest (the nearest of equals), with its rank; `None` skips it.
    fn source_ranked<R: Ord>(&self, w: &dyn World, near: Pos, rank: impl Fn(Pos, &str) -> Option<R>) -> Option<(Pos, String, R)> {
        let open = self.rt.stockpiles.iter().copied().filter(|&p| !w.is_colony_storage(p) || self.may_use_colony_chest(w, p));
        self.source_ranked_in(w, open.chain(self.source_terminals()).collect(), near, rank)
    }

    pub(crate) fn source_ranked_in<R: Ord>(&self, w: &dyn World, from: Vec<Pos>, near: Pos, rank: impl Fn(Pos, &str) -> Option<R>) -> Option<(Pos, String, R)> {
        from.into_iter()
            .flat_map(|p| self.contents(w, p).unwrap_or_default().into_keys().map(move |k| (p, k)))
            .filter(|(p, k)| self.available(w, *p, k) > 0)
            .filter_map(|(p, k)| rank(p, &k).map(|r| (p, k, r)))
            .filter(|s| self.takeable(s.0, &s.1))
            .min_by(|a, b| b.2.cmp(&a.2).then_with(|| (!self.is_terminal(a.0), manhattan(a.0, near)).cmp(&(!self.is_terminal(b.0), manhattan(b.0, near)))))
    }

    /// Whether the acting colonist may use the container at `p`: no hive by it, and no walk there lately failed.
    pub(crate) fn reachable(&self, p: Pos) -> bool {
        !self.hive_hides(p) && self.walk_open(p)
    }

    /// [`Camp::reachable`] for a wanted `item`, remembered when a hive hides it.
    pub(crate) fn takeable(&self, p: Pos, item: &str) -> bool {
        !self.hides(p, item) && self.walk_open(p)
    }

    fn walk_open(&self, p: Pos) -> bool {
        self.rt.acting.is_none_or(|c| !self.rt.no_path.contains_key(&(c, p)) && !self.rt.reach.blocks(c, p))
    }

    /// [`Camp::hive_hides`] for `item`, remembered for the shortage it may cause.
    pub(crate) fn hides(&self, p: Pos, item: &str) -> bool {
        let hidden = self.hive_hides(p);
        if hidden {
            self.rt.hive_hid.borrow_mut().insert(item.to_owned());
        }
        hidden
    }

    /// Records the shortage name `label` when a hive hid an item that `serves` it.
    pub(crate) fn hid_any(&self, label: &str, serves: impl Fn(&str) -> bool) {
        let mut hid = self.rt.hive_hid.borrow_mut();
        if hid.iter().any(|item| serves(item)) {
            hid.insert(label.to_owned());
        }
    }

    /// Whether a hive or its allowed area keeps the acting colonist from `p`.
    pub(crate) fn hive_hides(&self, p: Pos) -> bool {
        (!self.infest_sites.is_empty() || !self.areas.list.is_empty())
            && self.rt.acting.and_then(|id| self.index(id)).is_some_and(|i| super::infest::forbids(self, &self.colonists[i], p))
    }

    /// Unreserved stockpile `item` colonist `i` may fetch: [`Camp::stock`] less what a hive or its area keeps it from.
    pub(crate) fn stock_for(&self, i: usize, w: &dyn World, item: &str) -> u32 {
        let c = &self.colonists[i];
        self.supply_containers(w)
            .into_iter()
            .filter(|p| self.is_stock(*p) && !super::infest::forbids(self, c, *p))
            .map(|p| self.available(w, p, item))
            .sum()
    }

    /// Unreserved stock of `item` across the stockpile.
    pub fn stock(&self, w: &dyn World, item: &str) -> u32 {
        self.supply_containers(w).into_iter().filter(|p| self.is_stock(*p)).map(|p| self.available(w, p, item)).sum()
    }

    /// `item` in the stockpile and in the packs that will get there: what the colony already has of it.
    pub(crate) fn stock_and_packs(&self, w: &dyn World, item: &str) -> u32 {
        let builds = |c: &Colonist| matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Place { .. } | JobKey::Fill { .. })));
        let packs = (0..self.colonists.len())
            .filter(|&i| self.can_bring(i) && !builds(&self.colonists[i]))
            .map(|i| w.cargo(self.colonists[i].id).get(item).copied().unwrap_or(0));
        self.stock(w, item) + packs.sum::<u32>()
    }

    /// Whether what colonist `i` carries can still come in: it is here, up and takes its own orders.
    fn can_bring(&self, i: usize) -> bool {
        let c = &self.colonists[i];
        c.prisoner.is_none() && !c.drafted && !self.rt.downed.contains(&c.id) && !self.colonist_away_on_caravan(i)
    }

    /// Whether a stockpile chest takes `item` and has room for it.
    fn takes_now(&self, w: &dyn World, item: &str) -> bool {
        self.rt.stockpiles.iter().any(|&p| self.accepts(p, item) && !self.rt.no_room.contains_key(&(p, item.to_owned())) && w.has_room(p, item))
    }

    /// [`ui::build::food_short`](super::ui::build::food_short), read once a tick.
    fn food_short_now(&self, w: &dyn World) -> bool {
        let now = w.time();
        if let Some((_, short)) = self.rt.food_short.get().filter(|(at, _)| *at == now) {
            return short;
        }
        let short = super::ui::build::food_short(self, w);
        self.rt.food_short.set(Some((now, short)));
        short
    }

    /// Whether these hold a batch of something a stockpile has room for and is short of: under a batch, or under
    /// its keep minimum.
    fn owes_stock<'a>(&self, w: &dyn World, mut load: impl Iterator<Item = (&'a String, &'a u32)>) -> bool {
        load.any(|(item, n)| *n >= UNLOAD_BATCH && self.stock(w, item) < self.wants.get(item).copied().unwrap_or(0).max(UNLOAD_BATCH) && self.takes_now(w, item))
    }

    /// Whether colonist `i`, on a farm or shearing job, goes on with its load: it has a free slot, more to gather
    /// is near, nobody waits for what it holds, and a colony short of food is not kept waiting for a harvest.
    fn keeps_gathering(&self, i: usize, w: &dyn World, job: &Job, cargo: &Counts) -> bool {
        let id = self.colonists[i].id;
        if w.cargo_free_slots(id) == 0 || self.owes_stock(w, cargo.iter().filter(|(item, _)| !is_sown_seed(item))) {
            return false;
        }
        let from = w.colonist_pos(id).map(block_of).unwrap_or(job.at);
        let near = |p: Pos| (0..3).all(|k| (p[k] - from[k]).abs() <= GATHER_REACH);
        let shearing = job.detail == Detail::Shear;
        let more = |j: &Job| if shearing { j.detail == Detail::Shear } else { j.detail == Detail::Harvest && still_open(j, w) };
        if !(near(job.at) && more(job)) && !self.rt.board.iter().any(|j| near(j.at) && more(j)) {
            return false;
        }
        !(cargo.keys().any(|item| super::crops::CROP_DEFS.iter().any(|d| d.produce == item)) && self.food_short_now(w))
    }

    pub(crate) fn stock_for_order(&self, w: &dyn World, item: &str, order: Option<u32>) -> u32 {
        let held: u32 = self.supply_containers(w).into_iter().map(|p| self.available_for_order(w, p, item, order)).sum();
        if held > 0 { held } else { self.ground_available(w, item) }
    }

    pub fn order_missing(&self, order_id: u32) -> &[(String, u32)] {
        self.rt.build_supply.order_missing(order_id)
    }

    pub fn order_reserved(&self, order_id: u32, item: &str) -> u32 {
        let inflight: u32 = self
            .colonists
            .iter()
            .filter_map(|c| c.task.as_ref())
            .filter(|t| {
                let mine = |k: &JobKey| matches!(k, JobKey::Deliver { order, .. } | JobKey::Place { order, .. } | JobKey::Fill { order, .. } if *order == order_id);
                matches!(&t.kind, TaskKind::Job(k) if mine(k)) || t.extra.iter().any(mine)
            })
            .flat_map(|t| t.reserved.iter().filter(|r| r.1 == item).map(|r| r.2))
            .sum();
        self.rt.build_supply.order_reserved(order_id, item) + inflight
    }

    pub fn order_waiting(&self, order_id: u32) -> bool {
        self.rt.build_supply.is_waiting(order_id)
    }

    // B7 hook: frees reserved materials when a player contributes a ghost block.
    pub fn release_order_material(&mut self, order_id: u32, item: &str, count: u32) -> u32 {
        let freed = self.rt.build_supply.release_material(order_id, item, count);
        self.rt.last_plan = None;
        freed
    }

    // ---------------------------------------------------------------- the loop

    pub fn tick(&mut self, w: &mut dyn World) {
        let now = w.time();
        let observed_tick = self.rt.last_tick.is_some_and(|t| t.checked_add(1) == Some(now));
        let dt = self.rt.last_tick.map_or(1, |t| now.saturating_sub(t).clamp(0, 200)) as f32;
        self.rt.last_tick = Some(now);
        self.rt.day_ahead = w.day_clock() as i64 - now as i64;
        self.refresh_network(w, now);
        // W1-abandoned
        if let Some(in_range) = self.rt.managers_in_range {
            let away_dt = (dt as u32).saturating_mul(self.rt.rules.debug_away_speed.max(1) as u32);
            if in_range || away_dt > 0 {
                if let Some(note) = super::abandon::tick_away(self, in_range, away_dt) {
                    self.rt.abandon_notice = Some(note);
                }
            }
        }
        for (id, activity) in std::mem::take(&mut self.rt.force_play) {
            if let Some(i) = self.index(id) {
                if let Some(task) = self.force_play(i, w, activity, now) {
                    self.abort(i);
                    self.colonists[i].task = Some(task);
                }
            }
        }
        for (id, kind, target) in std::mem::take(&mut self.rt.force_break) {
            if let Some(i) = self.index(id) {
                if self.colonists[i].prisoner.is_some() {
                    let mut p = self.colonists[i].prisoner.clone().expect("prisoner");
                    self.begin_prisoner_break(i, &mut p, kind, kind.tier(), super::mind::Cause::Debug, now);
                    self.colonists[i].prisoner = Some(p);
                } else if self.colonists[i].mind.active.is_none() {
                    self.start_break(i, w, kind, kind.tier(), target, super::mind::Cause::Debug, now);
                }
            }
        }
        if !self.rt.rules.task_queue {
            self.rt.reach.clear_pickup_work();
            self.rt.retry_after.clear();
            self.rt.material_wait.clear();
            self.clear_material_status(None);
        }
        self.rt.reach.begin(now);
        if self.rt.last_threats.is_none_or(|t| now >= t + THREAT_EVERY || now < t) {
            self.rt.last_threats = Some(super::scheduler::mark(now, THREAT_EVERY, self.rt.stagger, super::scheduler::Pass::Threats));
            self.refresh_carried_lights(w);
            self.watch(w);
            super::animals::tick(self, w, now);
            super::mobs::tick(self, w, now);
            super::caravan::tick(self, w, now);
            super::caravan_travel::lead(self, w, now);
            super::defence::threats(self, w);
            super::pvp_battle::sight(self, w);
            self.draft_threats(w);
            self.guard_upkeep(w, now);
            self.refresh_reach(w);
        }
        super::animals::leading::tick(self, w, now);
        self.lap(Part::Watch);
        let claim = super::claims::Claim::of(self);
        self.rt.colony_chest_scan.refresh(&mut self.colony_chests, &claim, w, now);
        if std::mem::take(&mut self.rt.replan) || self.rt.last_plan.is_none_or(|t| now >= t + PLAN_EVERY || now < t) {
            self.rt.last_plan = Some(super::scheduler::mark(now, PLAN_EVERY, self.rt.stagger, super::scheduler::Pass::Plan));
            self.convert_vanilla_beds(w);
            w.stand_still(true);
            self.plan(w);
            w.stand_still(false);
        }
        self.step_craft_planning(w);
        self.lap(Part::Plan);
        self.step_iceboxes(w);
        self.pay_refunds(w);
        self.pay_returns(w);
        self.step_ledger(w);
        self.step_parts(w, now);
        self.corpse_pass(w);
        self.body_pass(w, now, dt);
        let fade = self.rt.rules.skill_decay_percent.max(0) as u64;
        self.fade_pass(dt as u64, fade, now);
        for colonist in &self.colonists {
            w.set_traversal(colonist.id, colonist.body.traversal());
            // A downed crawler is in a hurry too.
            w.set_careful(colonist.id, may_crouch(colonist) && !self.rt.downed.contains(&colonist.id));
            // From its first tick: only the body ends a colonist, so no blow may before it is asked.
            if self.body_lives(colonist) {
                w.protect_from_death(colonist.id, true);
            }
            w.set_bounds(colonist.id, super::areas::of(self, colonist).map(|a| a.cells.0.clone()));
        }
        self.lap(Part::Upkeep);
        // FIRE-F4
        self.fight_tick(w, now);
        self.brawl_watch(w, now);
        for i in 0..self.colonists.len() {
            self.rt.acting = Some(self.colonists[i].id);
            let busy = self.colonists[i].task.is_some();
            self.step(i, w, now, dt, observed_tick, &claim);
            // A failed or dropped task with blocks queued goes on to the next in this tick.
            if busy && self.colonists[i].task.is_none() && !self.colonists[i].queue.is_empty() {
                self.rt.dispatch_now = true;
            }
        }
        self.rt.acting = None;
        self.lap(Part::Colonists);
        let hold = self.queue_follow_ups(w, now);
        // A builder done with a block takes the next at once (after the plan, if that must run first).
        let next = !hold && !self.rt.replan && std::mem::take(&mut self.rt.dispatch_now);
        if next || self.rt.last_dispatch.is_none_or(|t| now >= t + DISPATCH_EVERY || now < t) {
            self.rt.last_dispatch = Some(super::scheduler::mark(now, DISPATCH_EVERY, self.rt.stagger, super::scheduler::Pass::Dispatch));
            self.send_rescuers(w, now);
            self.send_self_tenders(w, now);
            self.send_guest_tenders(w, now);
            // FIRE-F4: after the rescues, before any other work.
            self.send_firefighters(w, now);
            let unfed = self.send_feeders(w, now);
            w.stand_still(true);
            self.dispatch(w, now);
            w.stand_still(false);
            self.report_unfed(&unfed, now);
            super::defence::assign(self, w);
        }
        self.note_switches();
        self.queue_tally(now);
        self.lap(Part::Dispatch);
        if self.rt.last_social.is_none_or(|t| now >= t + SOCIAL_EVERY || now < t) {
            self.rt.last_social = Some(super::scheduler::mark(now, SOCIAL_EVERY, self.rt.stagger, super::scheduler::Pass::Social));
            self.exposure_pass(w, now);
            self.ash_pass(w, now);
            self.observe_corpses(w, now);
            // KIDNAP (begin)
            super::captivity::social_pass(self, w, now);
            // KIDNAP (end)
            self.social(w, now);
            self.inspiration_pass(w, now);
            self.social_events_pass(w, now);
            self.tonic_pass(w, now);
            self.body_speeds(w);
        }
        self.lap(Part::Social);
        self.ash_sweep(w, now);
        self.jail_tick(w, now, dt as u32);
        self.faction_tick(now);
        self.story_tick(w, now);
        self.trade_tick(w, now);
        self.comms_step(w, now);
        self.mind_walkouts(w);
        self.banish_pass(w, now);
        if self.rt.last_modules.is_none_or(|t| now >= t + super::modules::EVERY || now < t) {
            self.rt.last_modules = Some(super::scheduler::mark(now, super::modules::EVERY, self.rt.stagger, super::scheduler::Pass::Modules));
            super::modules::tick(self, w, now);
        }
        super::research_tree::tick(self, w, now);
        self.lap(Part::Events);
        // RAIDS: the schedule and the running raid (R0 and R2), movement, fate, fire, kidnapping.
        super::raids::tick(self, w);
        super::endgame::tick(self, w, now);
        super::raid_move::tick(self, w);
        super::raid_fate::tick(self, w);
        super::mobs::constructs::tick(self, w);
        super::raid_fire::tick(self, w);
        self.gear_tick(w, now);
        super::pvp::camp_tick(self, w);
        super::kidnap::tick(self, w);
        self.lap(Part::Raids);
        // FIRE-F1
        self.fire_tick(w, now);
        // FILTH-FL2
        self.filth_sources_tick(w, now);
        // FILTH-FL1
        self.filth_tick(w);
        // REPAIR-RP1
        self.damage_tick(w, now);
        super::infest::tick(self, w, now);
        if self.rt.queue_snapshot_pending.is_some() { self.capture_queue_snapshot(w, now); }
        self.sample_ai(w, now);
        self.lap(Part::Hazards);
    }

    pub(crate) fn lap(&mut self, part: Part) {
        if let Some(laps) = &mut self.rt.laps {
            laps.lap(part);
        }
    }

    /// B-2: fills the faction book on first use and applies the daily drift.
    fn faction_tick(&mut self, now: u64) {
        let seed = (self.owner as u64) ^ ((self.owner >> 64) as u64) ^ (self.center[0] as u64).wrapping_mul(0x9E37_79B9) ^ (self.center[2] as u64).wrapping_mul(0x85EB_CA6B);
        self.factions.ensure(seed, self.trade.legacy_goodwill);
        self.factions.daily(now);
    }

    // ---------------------------------------------------------------- bodies (BP1)

    /// The blows colonists took become wounds; once a game hour the wounds heal and bleed.
    fn body_pass(&mut self, w: &mut dyn World, now: u64, dt: f32) {
        self.apply_set_downs(w, now);
        self.carry_follow(w);
        super::animals::butcher::carry_follow(self, w);
        if !self.rt.downed_seen {
            for i in 0..self.colonists.len() {
                self.update_downed(i, w, now);
            }
            self.rt.downed_seen = true;
        }
        for i in 0..self.colonists.len() {
            let id = self.colonists[i].id;
            if self.colonists[i].body_rng.0 == BODY_RNG_UNSEEDED {
                self.colonists[i].body_rng = super::body::Rng::new(self.colonists[i].uuid as u64 ^ BODY_RNG_UNSEEDED);
            }
            let hits = w.drain_hits(id);
            if !hits.is_empty() {
                self.apply_hits(i, w, hits, now);
            }
            self.release_lost_hands(i, w);
        }
        self.drip_blood(w, now);
        self.rt.body_acc += dt;
        if self.rt.body_acc < BODY_HOUR {
            return;
        }
        let hours = (self.rt.body_acc / BODY_HOUR).floor();
        let regen = super::research_effects::regeneration_mult(self);
        self.rt.body_acc -= hours * BODY_HOUR;
        for i in 0..self.colonists.len() {
            let on_barred = super::bed_convert::sleep_bed(&self.colonists[i]).is_some_and(|b| self.barred_bed(w, b));
            let away = self.colonist_away_on_caravan(i);
            let observed = self.is_observed(i, &*w);
            let c = &mut self.colonists[i];
            let rest = if !c.asleep {
                super::body::Rest::Active
            } else if c.sickbed.is_some() {
                super::body::Rest::Hospital
            } else if c.bed.is_some() || on_barred {
                super::body::Rest::Bed
            } else {
                super::body::Rest::Ground
            };
            let (before, blood, had_sick) = (c.body.health_fraction(), c.body.blood, c.body.revival_sickness.is_some());
            let had_psych = c.body.revival_effects.iter().find(|e| e.kind == super::revival::SideEffectKind::RevivalPsychosis).map(|e| e.severity);
            if c.guarded_from_illness(now) {
                c.body.ward_wounds();
            }
            let was_ill = c.body.disease;
            c.body.heal(&mut c.body_rng, hours * regen, rest);
            if observed {
                c.body.sicken(hours, rest);
            }
            let vomit = c.body.revival_sickness.is_some_and(|s| c.body_rng.chance(s.vomit_chance(hours)));
            let psych_break = c.prisoner.is_none()
                && !away
                && c.mind.active.is_none()
                && c.body.revival_effects.iter().any(|e| e.kind == super::revival::SideEffectKind::RevivalPsychosis && e.severity >= 0.4)
                && c.body_rng.chance((0.12 * hours).clamp(0.0, 1.0));
            let now_sick = c.body.revival_sickness.is_some();
            let now_psych = c.body.revival_effects.iter().find(|e| e.kind == super::revival::SideEffectKind::RevivalPsychosis).map(|e| e.severity);
            let cid = c.id;
            self.note_illness(i, was_ill);
            if vomit {
                if let Some(pos) = w.colonist_pos(cid).map(block_of) {
                    self.rt.vomits.push(pos);
                }
            }
            if psych_break {
                self.start_break(i, w, super::mind::BreakKind::Berserk, super::mind::Tier::Extreme, None, super::mind::Cause::Mood, now);
            }
            // A blood change alone counts too: extreme loss holds the health share still down to death.
            if (self.colonists[i].body.health_fraction() - before).abs() > 1e-4
                || self.colonists[i].body.blood != blood
                || now_sick != had_sick
                || now_psych != had_psych
            {
                self.sync_body(i, w, now);
            }
        }
        self.dose_pass(w);
        self.chronic_pass(w, now, hours);
        self.part_aging(w, hours);
    }

    /// Applies the hits a colonist took to its body, then tells the entity how healthy it is.
    pub(crate) fn apply_hits(&mut self, i: usize, w: &mut dyn World, hits: Vec<super::Hit>, now: u64) {
        let id = self.colonists[i].id;
        if self.rt.body_dead.contains(&id) { return; }
        super::pvp_battle::struck(self, i);
        let armour = super::body_armour::dressed(w.armour(id), self.colonists[i].apparel.worn());
        let burn_settings = super::burns::Settings::of(&self.rt.rules);
        let firefighting = matches!(
            self.colonists[i].task.as_ref().map(|t| &t.kind),
            Some(TaskKind::Job(k)) if super::fire_fighting::is_fire_work(k)
        );
        let mut finished = false;
        for hit in &hits {
            if self.gear_stops(i, w, hit, now) || self.shield_blocks(i, w, hit, now) {
                continue;
            }
            let hit_kind = w.hit_kind(hit);
            let penetration = w.penetration(hit);
            let was_down = self.rt.downed.contains(&id);
            let c = &mut self.colonists[i];
            let harmed = if let Some(burn_src) = super::burns::BurnSource::from_damage_type(&hit.source).filter(|_| burn_settings.fire_burns) {
                let outcome = super::burns::apply_colonist_burn(
                    &mut c.body,
                    &mut c.body_rng,
                    burn_src,
                    hit.raw.max(hit.fin),
                    armour.as_ref(),
                    1.0,
                    burn_settings,
                    firefighting,
                );
                if outcome.burn_points > 0.0 {
                    *self.fires.burns.entry(id.0).or_default() += outcome.burn_points;
                }
                self.wear_burned(w, id, &outcome.wear);
                !outcome.blows.is_empty()
            } else {
                let aimed = super::body_armour::aimed(&c.body, &mut c.body_rng, hit, hit_kind, armour.as_ref());
                let landed = super::body_armour::apply_hit_kind(&mut c.body, &mut c.body_rng, aimed.as_ref().unwrap_or(hit), armour.as_ref(), 1.0, hit_kind, penetration);
                let harmed = !landed.blows.is_empty() || matches!(hit_kind, super::body::HitKind::Instant);
                if let Some(report) = landed.report(&c.body) {
                    w.hit_report(&report);
                }
                if let Some(wear) = landed.wear {
                    self.garments_hit(id, wear.kind, wear.damage);
                    w.wear_armour(id, wear.kind, wear.damage);
                }
                harmed
            };
            let c = &mut self.colonists[i];
            // C: a hit on a colonist who was already down may finish them (theme B's roll).
            if harmed && was_down && !finished && c.body.death().is_none() {
                let kind = match hit_kind {
                    super::body::HitKind::Wound(d) => d,
                    super::body::HitKind::Profiled(profile) => profile.injury,
                    _ => super::body::Damage::Blunt,
                };
                let frac = c.body.health_fraction();
                finished = super::downed::downed_roll(hit.fin.max(hit.raw), kind, frac, &mut c.body_rng);
            }
            if finished || self.colonists[i].body.is_dead() {
                if matches!(hit_kind, super::body::HitKind::Instant) || !self.protect_with_totem(i, w, now) {
                    break;
                }
                finished = false;
            }
        }
        if finished {
            let name = self.colonists[i].name.clone();
            let cause = line!("message.foundry_settlements.downed_roll_death", "%s was finished off while down.", name);
            self.kill_with(id, cause, "finished", w);
            return;
        }
        self.strip_unwearable(i, w);
        if let Some(death) = self.colonists[i].body.death() {
            self.kill_colonist(id, death, w);
        } else {
            self.sync_live_body(i, w, now);
        }
    }

    /// BN2: takes off the leggings or boots a lost leg (or a peg) can no longer wear; the item goes to cargo and
    /// from there to the stockpile with the rest of what a colonist carries.
    pub(crate) fn strip_unwearable(&mut self, i: usize, w: &mut dyn World) {
        let id = self.colonists[i].id;
        let worn = w.equipment(id);
        for slot in [Slot::Legs, Slot::Feet] {
            if worn.contains_key(&slot) && !super::body_look::can_wear(&self.colonists[i].body, slot) {
                let _ = w.equip(id, slot, None);
            }
        }
    }

    fn protect_with_totem(&mut self, i: usize, w: &mut dyn World, now: u64) -> bool {
        let colonist = &mut self.colonists[i];
        let id = colonist.id;
        if self.rt.body_dead.contains(&id) || colonist.body.slain { return false; }
        let mut recovered = colonist.body.clone();
        recovered.revive();
        if recovered.is_dead() || w.consume(id, "minecraft:totem_of_undying").is_err() {
            return false;
        }
        self.rt.totem_spent = true;
        colonist.body = recovered;
        colonist.burning = None;
        self.sync_live_body(i, w, now);
        w.show_totem(id);
        true
    }

    /// Sets the entity's health to the body's share (never 0 while the body lives: only the body ends a
    /// colonist), reads whether the colonist is down, and kills the entity when the body is dead.
    pub(crate) fn sync_body(&mut self, i: usize, w: &mut dyn World, now: u64) {
        if self.rt.body_dead.contains(&self.colonists[i].id) { return; }
        if let Some(death) = self.colonists[i].body.death() {
            if !self.protect_with_totem(i, w, now) {
                self.kill_colonist(self.colonists[i].id, death, w);
            }
        } else {
            self.sync_live_body(i, w, now);
        }
    }

    fn sync_live_body(&mut self, i: usize, w: &mut dyn World, now: u64) {
        let id = self.colonists[i].id;
        let max = w.health(id).map_or(20.0, |(_, m)| m);
        let frac = self.colonists[i].body.health_fraction();
        let protected = w.protect_from_death(id, true);
        w.set_health(id, super::downed::entity_health(frac, max, protected));
        self.update_downed(i, w, now);
        self.apply_body_speed(i, w, now);
    }

    /// C-downed-colonists: the one way a colonist ends: blood loss, a destroyed vital part (the body's
    /// `Death`), or the downed roll (`kill_with`). The kill is sent once.
    pub fn kill_colonist(&mut self, id: ColonistId, death: super::body::Death, w: &mut dyn World) {
        let Some(i) = self.index(id) else { return };
        let name = self.colonists[i].name.clone();
        let cause = line!("message.foundry_settlements.body_death", "%s died of %s.", name, death.line());
        self.kill_with(id, cause, death.code(), w);
    }

    /// Ends the colonist's entity with `cause`, once; the memorial keeps `code`.
    pub(crate) fn kill_with(&mut self, id: ColonistId, cause: Line, code: &'static str, w: &mut dyn World) {
        // Out of the world with a caravan: the death happens when they are put back.
        if self.index(id).is_some_and(|i| self.stowed(self.colonists[i].uuid)) {
            return;
        }
        if let Some(i) = self.index(id) {
            let uuid = self.colonists[i].uuid;
            self.cancel_draw(uuid);
            self.rt.crossbow_refusals.remove(&uuid);
        }
        self.rt.downed.retain(|d| *d != id);
        self.rt.carrying.retain(|(p, c)| *p != id && *c != id);
        self.rt.crawl.remove(&id);
        if self.rt.body_dead.contains(&id) {
            return;
        }
        self.rt.body_dead.push(id);
        self.rt.death_causes.insert(id, code);
        // B-4: the positions of who stands near, read before the death (the mourning runs in `died`).
        self.note_positions(&*w);
        // VILLAGES-V5: a win puts the id in `turning` before the kill; `apply_death` reads it.
        let now = self.rt.last_tick.unwrap_or(0);
        let turns = self.rt.rules.zombie_infection && self.index(id).is_some_and(|i| super::infected::roll(&mut self.colonists[i], w.difficulty_id(), now));
        if turns {
            self.rt.turning.push(id);
        }
        // The body is dead: the entity's death must go through (the hooks cancel it while protected).
        w.protect_from_death(id, false);
        if w.kill(id, &cause).is_ok() {
            self.rt.jail.notes.push(cause);
        } else if turns {
            self.rt.turning.retain(|t| *t != id);
        }
    }

    /// Whether the colonist lies downed.
    pub fn colonist_downed(&self, id: ColonistId) -> bool {
        self.rt.downed.contains(&id)
    }

    /// A downed colonist was taken away by raiders (theme B's kidnapping): they leave the roster.
    pub fn colonist_taken(&mut self, id: ColonistId) {
        let now = self.rt.last_tick.unwrap_or(0);
        self.colonist_taken_at(id, now);
    }

    pub(crate) fn colonist_taken_at(&mut self, id: ColonistId, now: u64) {
        let Some(i) = self.index(id) else { return };
        self.raid_lost(id);
        let was_prisoner = self.colonists[i].prisoner.is_some();
        self.rt.downed.retain(|d| *d != id);
        self.rt.carrying.retain(|(p, c)| *p != id && *c != id);
        self.rt.crawl.remove(&id);
        self.remove(id);
        if !was_prisoner {
            super::captive_thoughts::on_taken(self, id, now);
        }
        self.rt.last_pos.remove(&id);
    }

    /// Reads the colonist's body: down when consciousness fails, no leg works, or blood runs out. A colonist
    /// who goes down drops the task and lies on the ground; one who recovers stands up at once.
    pub(crate) fn update_downed(&mut self, i: usize, w: &mut dyn World, now: u64) {
        let id = self.colonists[i].id;
        if self.colonists[i].body.death().is_some() {
            self.rt.downed.retain(|d| *d != id);
            return;
        }
        let was = self.rt.downed.contains(&id);
        let st = super::downed::status_with(&self.colonists[i].body, was);
        let name = self.colonists[i].name.clone();
        if st.is && !was {
            self.undraft(i);
            // The first look after a load finds those who were down before.
            if self.rt.downed_seen && self.colonists[i].prisoner.is_none() {
                self.story_loss(super::storyteller::Loss::Downed, now);
            }
            self.rt.downed.push(id);
            self.lower_shield(i, w);
            self.rt.crawl.insert(id, super::crawl::Crawl::new(now));
            w.set_move_speed(id, 0.0);
            w.set_downed_body(id, !self.colonists[i].asleep, false);
            if !self.colonists[i].asleep {
                self.abort(i);
            }
            w.stop(id);
            w.set_pose(id, super::recreation::Pose::Lie as u8);
            self.colonists[i].sick = true;
            self.colonists[i].status = line!("status.foundry_settlements.downed", "Downed");
            self.rt.jail.notes.push(line!("message.foundry_settlements.colonist_down", "%s is down.", name));
        } else if !st.is && was {
            self.rt.downed.retain(|d| *d != id);
            self.rt.carrying.retain(|(p, _)| *p != id);
            self.rt.crawl.remove(&id);
            // A crawl under way ends here; the legs carry them from now on.
            w.stop(id);
            w.set_pose(id, 0);
            w.set_downed_body(id, false, false);
            w.set_move_speed(id, self.colonists[i].capacities().move_speed());
            self.colonists[i].status = idle();
            // A prisoner laid on a cot has no sleep task to wake it.
            if self.colonists[i].prisoner.is_some() {
                let _ = w.sleep(id, None);
            }
        }
    }

    /// A carried colonist rides with their carrier; the carry ends when either is gone or the carrier's
    /// task is no longer this rescue.
    fn carry_follow(&mut self, w: &mut dyn World) {
        if self.rt.carrying.is_empty() {
            return;
        }
        let carrying = std::mem::take(&mut self.rt.carrying);
        for (p, c) in carrying {
            let rescuing = self.index(c).is_some_and(|ci| {
                matches!(self.colonists[ci].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Rescue { patient })) if *patient == p.0)
            });
            if !rescuing || !self.rt.downed.contains(&p) {
                continue;
            }
            if let Some(pos) = w.colonist_pos(c) {
                w.place_colonist(p, [pos[0], pos[1] + 0.1, pos[2]]);
            }
            self.rt.carrying.push((p, c));
        }
    }

    /// The carrier `i` lifts the downed colonist `patient` (first run, at the patient), then lays them in
    /// the bed at `dest` (second run, at the bed) and the patient enters the sick-bed flow.
    pub(crate) fn carry_downed(&mut self, i: usize, w: &mut dyn World, patient: ColonistId, dest: Pos, now: u64) -> Result<bool, Reason> {
        let id = self.colonists[i].id;
        let Some(p) = self.index(patient) else { return Ok(true) };
        if !self.rt.downed.contains(&patient) {
            return Ok(true);
        }
        let Some(k) = self.rt.carrying.iter().position(|(pt, _)| *pt == patient) else {
            self.rt.carrying.push((patient, id));
            return Ok(true);
        };
        if self.rt.carrying[k].1 != id {
            return Ok(true);
        }
        w.lay_in_bed(patient, dest)?;
        self.rt.carrying.remove(k);
        self.settle_in_bed(p, dest, now);
        let name = self.colonists[p].name.clone();
        self.rt.jail.notes.push(line!("message.foundry_settlements.colonist_carried", "%s was carried to a bed.", name));
        // B-4: the one carried to safety is "Rescued" (the colony sim's Rescue job gives it to the rescued pawn).
        let carrier = self.colonists[i].name.clone();
        self.on_colonist_rescued_by(patient, super::journal::Rescuer::Colonist(carrier), now);
        Ok(true)
    }

    pub(crate) fn apply_body_speed(&self, i: usize, w: &mut dyn World, now: u64) {
        let c = &self.colonists[i];
        let sick = self.poison_mods(c.id, now);
        let down = self.rt.downed.contains(&c.id);
        let crawling = self.colonist_crawling(c.id);
        let factor = if crawling {
            1.0
        } else if down {
            0.0
        } else {
            let worn = w.equipment(c.id);
            let armour = worn.iter().filter(|(slot, _)| super::Slot::ARMOUR.contains(slot)).map(|(_, item)| item.as_str());
            c.capacities().move_speed() * sick.moving * sick.consciousness * super::goods::worn_speed(armour) * c.frenzy(super::inspirations::Kind::GoFrenzy, now) * c.tonics.effects(now).step
        };
        let _ = w.set_move_speed(c.id, factor);
    }

    /// Colonist `i`, laid in `bed`, rests there as a patient.
    pub(crate) fn settle_in_bed(&mut self, i: usize, bed: Pos, now: u64) {
        let hospital = self.hospital_beds().contains(&bed);
        let c = &mut self.colonists[i];
        c.sickbed = hospital.then_some(bed);
        c.sick = true;
        // Marked at once: the game wakes a sleeper by day, and only one marked asleep is laid down again.
        c.asleep = true;
        c.task = Some(Task::new(TaskKind::Sleep, vec![Stage::new(bed, Action::Sleep { bed })], vec![], now));
    }

    /// Each social pass: a hurt body walks slower.
    pub(crate) fn body_speeds(&mut self, w: &mut dyn World) {
        let now = w.time();
        let health_bonus = super::research_effects::health_bonus(self);
        for i in 0..self.colonists.len() {
            self.apply_body_speed(i, w, now);
            let c = &self.colonists[i];
            let down = self.rt.downed.contains(&c.id);
            let crawling = self.colonist_crawling(c.id);
            let in_bed = c.asleep || matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Sleep));
            w.set_downed_body(c.id, down && !in_bed, crawling);
            let _ = w.set_health_bonus(c.id, health_bonus);
        }
    }

    /// TS1-comfort: each colonist's exposure to the temperature where it stands (room or outdoors)
    /// against the comfort range of what it wears: hypothermia and heatstroke grow and fade, the
    /// thermal thoughts are held, and a colonist at 100 % dies. Runs before the social pass.
    pub(crate) fn exposure_pass(&mut self, w: &mut dyn World, now: u64) {
        use super::exposure::{Cause, Event};
        for i in 0..self.colonists.len() {
            let id = self.colonists[i].id;
            let Some(pos) = w.colonist_pos(id) else { continue };
            let spot = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
            let Some(ambient) = self.forced_temp(id, spot, now).or_else(|| self.temp_at(w, spot)) else { continue };
            let c = &mut self.colonists[i];
            let comfort = super::garments::comfort_range(c.apparel.worn());
            let ticks = if c.exposure.last == 0 { SOCIAL_EVERY } else { now.saturating_sub(c.exposure.last) } as u32;
            c.exposure.last = now;
            c.exposure.seen = Some(ambient);
            let (was_hypo, was_heat) = c.exposure.serious();
            let event = c.exposure.pass(ambient, comfort, ticks);
            for (key, raw) in c.exposure.feel(ambient, comfort) {
                if let Some(def) = super::thoughts::find(key) {
                    c.thoughts.add_def(def, raw, now, &c.traits, None);
                }
            }
            let (cold, hot) = c.exposure.sleep_watch(c.asleep, ambient, comfort);
            if cold < 0 {
                c.thoughts.add_def(&super::thoughts::SLEPT_COLD, cold, now, &c.traits, None);
            }
            if hot < 0 {
                c.thoughts.add_def(&super::thoughts::SLEPT_HOT, hot, now, &c.traits, None);
            }
            let (now_hypo, now_heat) = c.exposure.serious();
            let name = c.name.clone();
            if now_hypo && !was_hypo {
                self.rt.jail.notes.push(line!("message.foundry_settlements.freezing", "%s is freezing.", &name));
            }
            if now_heat && !was_heat {
                self.rt.jail.notes.push(line!("message.foundry_settlements.heatstroke", "%s is suffering heatstroke.", &name));
            }
            if let Event::Died(cause) = event {
                let msg = match cause {
                    Cause::Hypothermia => line!("message.foundry_settlements.froze_to_death", "%s froze to death.", &name),
                    Cause::Heatstroke => line!("message.foundry_settlements.died_heatstroke", "%s died of heatstroke.", &name),
                };
                self.die_of_exposure(w, id, msg, cause.name());
            }
        }
    }

    /// Kills a colonist the weather was too much for, once.
    pub(crate) fn die_of_exposure(&mut self, w: &mut dyn World, id: ColonistId, msg: Line, cause: &'static str) {
        if self.rt.body_dead.contains(&id) {
            return;
        }
        self.rt.body_dead.push(id);
        self.note_positions(&*w);
        self.rt.death_causes.insert(id, cause);
        // As in `kill_with`: the hooks cancel the death of a protected entity.
        w.protect_from_death(id, false);
        if w.kill(id, &msg).is_ok() {
            self.rt.jail.notes.push(msg);
        } else {
            // Still alive, so the next pass tries again.
            self.rt.death_causes.remove(&id);
            self.rt.body_dead.retain(|d| *d != id);
        }
    }

    /// Whether `c` counts as an active threat to this camp (spec 0.3).
    pub(crate) fn is_threat(&self, c: &Creature) -> bool {
        if c.downed || c.corpse {
            return false;
        }
        (c.is_threat() && !super::mobs::piglins::spares(self, c)) || (c.tamed && super::animals::allegiance::hostile_to(self, c))
    }

    /// Looks for monsters near the camp and animals in its pastures.
    pub(crate) fn watch(&mut self, w: &dyn World) {
        let r = self.radius.min(32);
        let pastures: Vec<&Zone> = self.zones.iter().filter(|z| z.kind == ZoneKind::Pasture).collect();
        let mut threats = Vec::new();
        let mut wild = Vec::new();
        let mut downed = Vec::new();
        let mut dead = Vec::new();
        let mut tamed = Vec::new();
        for c in w.creatures(self.center, r) {
            if c.corpse {
                dead.push(c);
                continue;
            }
            if c.downed {
                downed.push(c);
                continue;
            }
            if self.is_threat(&c) {
                threats.push(c);
                continue;
            }
            if c.tamed {
                tamed.push(c);
                continue;
            }
            let def = w.animal_def(&c.kind);
            if !c.hostile && super::animals::data::is_huntable(&c.kind, def.as_ref()) && super::animals::pens::pen_at(&self.zones, block_of(c.pos)).is_none() {
                wild.push(c);
            }
        }
        let mut animals = Vec::new();
        for z in &pastures {
            let reach = ((z.max[0] - z.min[0]).max(z.max[2] - z.min[2]) / 2 + 2).max(4);
            for c in w.creatures(z.center(), reach) {
                if !super::animals::pens::holds_cell(&self.zones, z, block_of(c.pos)) {
                    continue;
                }
                if c.corpse {
                    if !dead.iter().any(|d| d.handle == c.handle) {
                        dead.push(c);
                    }
                    continue;
                }
                if c.downed {
                    if !downed.iter().any(|d| d.handle == c.handle) {
                        downed.push(c);
                    }
                    continue;
                }
                if !self.is_threat(&c) && (!c.hostile || c.tamed) {
                    if c.tamed && !tamed.iter().any(|t| t.handle == c.handle) {
                        tamed.push(c.clone());
                    }
                    animals.push((z.id, c));
                }
            }
        }
        self.rt.threats = threats;
        self.rt.wild = wild;
        self.rt.animals = animals;
        self.rt.downed_animals = downed;
        self.rt.dead_animals = dead;
        self.rt.tamed_animals = tamed;
        self.refresh_animal_min_handling(w);
    }

    /// Caches `min_handling` for every kind currently in the herd or last scan so `permitted` can gate `Tame` jobs.
    fn refresh_animal_min_handling(&mut self, w: &dyn World) {
        let mut kinds: Vec<String> = self.herd.iter().map(|h| h.kind.clone()).collect();
        for c in (self.rt.animals.iter().map(|(_, a)| a))
            .chain(self.rt.wild.iter())
            .chain(self.rt.downed_animals.iter())
            .chain(self.rt.tamed_animals.iter())
        {
            if !kinds.iter().any(|k| k == &c.kind) {
                kinds.push(c.kind.clone());
            }
        }
        for kind in kinds {
            if let Some(def) = w.animal_def(&kind) {
                self.rt.animal_min_handling.insert(kind, def.min_handling());
            }
        }
    }

    /// Re-derives the board from orders, zones, workplaces and the world.
    pub fn plan(&mut self, w: &dyn World) {
        let now = w.time();
        self.rt.planned_at = now;
        self.rt.sent.retain(|s| s.3 + 2400 > now);
        self.rt.backoff.retain(|_, (until, _)| *until > now);
        self.rt.no_path.retain(|_, until| *until > now);
        self.rt.sleep_retry.retain(|_, until| *until > now);
        self.rt.no_room.retain(|_, until| *until > now);
        self.rt.mods = blueprint::MOD_BLOCKS.iter().map(|m| m.block).filter(|b| w.installed(b)).map(str::to_owned).collect();
        self.scan(w);
        self.update_rooms(w);
        // Before builders reserve: direct crafts nobody took are planned anew.
        self.drop_idle_direct(|_| true);
        self.hold_craft_stock(w);
        if self.rt.grounds.scanned.is_none_or(|t| now >= t + super::recreation::SCAN_EVERY || now < t) {
            self.rt.grounds = super::recreation::Grounds::scan(self.center, self.radius, w);
            self.rt.grounds.scanned = Some(now);
        }
        self.rt.needs = self.wants.iter().filter_map(|(item, n)| {
            let have = self.stock(w, item);
            (have < *n).then(|| (item.clone(), n - have))
        }).collect();
        let mut board = Vec::new();
        self.hold_craft_stock(w);
        self.drop_terminal_parts(w);
        self.plan_builds(w, &mut board, now);
        self.plan_farms(w, &mut board);
        self.plan_furnace_orders(w, &mut board);
        self.plan_cooking(w, &mut board);
        self.refresh_animal_min_handling(w);
        self.plan_professions(w, &mut board);
        let cobblestone = self.stock_and_packs(w, "minecraft:cobblestone");
        super::mine_ask::plan(self, cobblestone);
        self.plan_diet(w, now);
        self.plan_needs(now);
        self.plan_electrician(w, &mut board);
        self.plan_net(w);
        self.plan_road_cable(w, &mut board, now);
        self.plan_battery_swaps(w, &mut board);
        super::defences::plan(self, w, &mut board);
        self.plan_revivals(w, &mut board);
        super::caravan::plan(self, w, &mut board);
        self.rt.board = board;
    }

    /// Finds stockpile containers, beds, stations, smelters, tables and desks in the camp's zones and
    /// radius.
    pub(crate) fn scan(&mut self, w: &dyn World) {
        let mut stockpiles = Vec::new();
        for z in self.zones.iter().filter(|z| z.kind == ZoneKind::Stockpile) {
            stockpiles.extend(z.cells().filter(|&p| w.container(p).is_some()));
        }
        // Built warehouse containers also serve as colony stock.
        for wp in self.workplaces.iter().filter(|wp| wp.building_id() == "warehouse") {
            if w.container(wp.station).is_some() && !stockpiles.contains(&wp.station) {
                stockpiles.push(wp.station);
            }
        }
        for o in self.orders.iter().filter(|o| o.done && o.blueprint.building_id().as_deref() == Some("warehouse")) {
            for k in 0..o.blueprint.parts.len() {
                let p = o.part_pos(k);
                if w.container(p).is_some() && !stockpiles.contains(&p) {
                    stockpiles.push(p);
                }
            }
        }
        // Staging containers, machines and views of other containers are not stock for others to draw on.
        stockpiles.retain(|p| !self.is_open_staging(*p) && !self.machines.iter().any(|m| m.at == *p) && !w.block_in_tag(*p, super::colony_chests::STOCK_VIEW));
        self.rt.stockpiles = stockpiles;
        self.rt.stores_seen = super::caravan_travel::stores_loaded(self, w);
        let wanted = super::event_ground::wanted_blocks(&self.event_registry());
        let mut seen = std::collections::BTreeSet::new();
        let (c, r) = (self.center, self.radius.min(16));
        let (mut beds, mut stations, mut smelters, mut tables, mut desks) = (vec![], vec![], vec![], vec![], vec![]);
        let mut home_beds = Vec::new();
        let mut medical_beds = Vec::new();
        let (mut fires, mut litter, mut art) = (vec![], vec![], vec![]);
        let mut iceboxes: Vec<Pos> = vec![];
        let mut electric_freezers: Vec<Pos> = vec![];
        let mut sculpt_tables = vec![];
        let mut benches: Vec<Pos> = vec![];
        let mut production: Vec<(Pos, String)> = vec![];
        let mut graves: Vec<Pos> = vec![];
        let mut slot_machines = vec![];
        let table = w.machines();
        let (mut butcher_tables, mut animal_beds, mut feed_troughs, mut feeding_spots) = (vec![], vec![], vec![], vec![]);
        let mut launch_tubes = vec![];
        let mut animal_spots = vec![];
        let (mut wedding_spots, mut party_spots) = (vec![], vec![]);
        let mut big_beds = BTreeMap::new();
        // FIRE-F4: the alarm sounds every bell the scan sees.
        let mut bells: Vec<Pos> = vec![];
        // Blocks this scan has no use for wherever they stand: told once, passed over from then on (until
        // the events ask for other blocks, or the machine rows change).
        let mut dull = std::mem::take(&mut self.rt.dull);
        if self.rt.dull_for != wanted || !std::sync::Arc::ptr_eq(&self.rt.dull_rows, &table) {
            dull.clear();
            self.rt.dull_for = wanted.clone();
            self.rt.dull_rows = std::sync::Arc::clone(&table);
        }
        let spots = w.find_blocks([c[0] - r, c[1] - 4, c[2] - r], [c[0] + r, c[1] + 4, c[2] + r], &|id| !dull.contains(id));
        for p in spots {
            let [x, y, z] = p;
            if let BlockView::Block { id, .. } = w.block(p) {
                if dull.contains(&id) || self.machines.iter().any(|m| m.at == p) {
                    continue;
                }
                let block = id.clone();
                let mut of_use = false;
                if table.row(&id).is_some() {
                    slot_machines.push(p);
                    of_use = true;
                }
                super::event_ground::see(&wanted, &mut seen, &id);
                let id = super::blueprint::acts_as(&id).to_owned();
                if super::workstation_rule::is_production(&id) {
                    production.push((p, id.clone()));
                    of_use = true;
                }
                if super::beds::definition(&id).is_some() {
                    if let Some(head) = super::beds::claim_pos(w, p) {
                        if !home_beds.contains(&head) { home_beds.push(head); }
                        if !beds.contains(&head) { beds.push(head); }
                        if id == super::beds::HOSPITAL_BED && !medical_beds.contains(&head) { medical_beds.push(head); }
                    }
                } else if super::animals::big_beds::is_big(&id) {
                    super::animals::big_beds::scan(w, p, &mut animal_beds, &mut big_beds);
                } else if id == super::animals::ANIMAL_BED {
                    animal_beds.push(p);
                } else if id == super::animals::ANIMAL_SLEEPING_SPOT {
                    animal_spots.push(p);
                } else if id.ends_with("_bed") {
                    // One claimable position per bed: skip the second half.
                    if !beds.iter().any(|&b: &Pos| manhattan(b, p) == 1) {
                        beds.push(p);
                    }
                } else if id == "minecraft:smoker" || id == "minecraft:furnace" {
                    stations.push(p);
                    if id == "minecraft:furnace" {
                        smelters.push(p);
                    }
                } else if id == "minecraft:blast_furnace" || id == super::power_machines::ELECTRIC_FURNACE {
                    smelters.push(p);
                } else if id == "minecraft:crafting_table" {
                    tables.push(p);
                } else if id == "minecraft:lectern" {
                    desks.push(p);
                } else if id == "minecraft:fire" || id == "minecraft:soul_fire" {
                    fires.push(p);
                } else if id == super::icebox::ICE_BOX {
                    iceboxes.push(p);
                } else if id == super::power_machines::ELECTRIC_FREEZER {
                    electric_freezers.push(p);
                } else if id == super::sculpture::TABLE {
                    sculpt_tables.push(p);
                } else if id == super::bionics::BENCH {
                    benches.push(p);
                } else if id == super::corpses::GRAVE {
                    graves.push(p);
                } else if id == super::animals::BUTCHER_TABLE {
                    butcher_tables.push(p);
                } else if id == super::animals::FEED_TROUGH {
                    feed_troughs.push(p);
                } else if id == super::animals::FEEDING_SPOT {
                    feeding_spots.push(p);
                } else if id == super::pod_launcher::LAUNCH_TUBE {
                    launch_tubes.push(p);
                } else if id == super::social_events::WEDDING_SPOT {
                    wedding_spots.push(p);
                } else if id.ends_with("dining_table") || id.ends_with("campfire") {
                    party_spots.push(p);
                } else if id == super::fire_fighting::BELL {
                    bells.push(p);
                } else if super::chores::ART.iter().any(|a| a.0 == id) {
                    art.push(p);
                } else if super::chores::litters_by_floor(&id) || super::chores::is_litter(&id, None) {
                    if super::chores::is_litter(&id, w.block([x, y - 1, z]).id()) {
                        litter.push((p, id));
                    }
                } else if !of_use && !wanted.contains(&block) && !wanted.contains(&id) && !super::part_spoil::is_part_block(&block) {
                    dull.insert(block);
                }
            }
        }
        self.rt.dull = dull;
        // Filth in the camp's rooms is seen however far they stand from the centre.
        for room in &self.rt.rooms.rooms {
            for &p in room.cells.iter() {
                let seen = (p[1] - c[1]).abs() <= 4 && (p[0] - c[0]).abs() <= r && (p[2] - c[2]).abs() <= r;
                if let (false, BlockView::Block { id, .. }) = (seen, w.block(p)) {
                    if super::chores::is_litter(&id, w.block([p[0], p[1] - 1, p[2]]).id()) {
                        litter.push((p, id));
                    }
                }
            }
        }
        // Beds of finished buildings are seen however far they stand from the centre (a hut across the
        // camp still takes patients and sleepers). A prison's beds are its prisoners'.
        let mut doctor_beds = Vec::new();
        for o in self.orders.iter().filter(|o| o.done) {
            let work = o.blueprint.building_id().and_then(|id| super::building::work_of(&id));
            if work == Some(Work::Warden) {
                continue;
            }
            for (k, part) in o.blueprint.parts.iter().enumerate() {
                let p = o.part_pos(k);
                if super::beds::definition(super::blueprint::acts_as(&part.block)).is_some() {
                    if let Some(bed) = super::beds::claim_pos(w, p) {
                        if !home_beds.contains(&bed) { home_beds.push(bed); }
                        if !beds.contains(&bed) { beds.push(bed); }
                        if work == Some(Work::Doctor) && !doctor_beds.contains(&bed) { doctor_beds.push(bed); }
                        if w.block(bed).id() == Some(super::beds::HOSPITAL_BED) && !medical_beds.contains(&bed) { medical_beds.push(bed); }
                    }
                    continue;
                }
                if super::animals::big_beds::is_big(&part.block) {
                    super::animals::big_beds::scan(w, p, &mut animal_beds, &mut big_beds);
                    continue;
                }
                if part.block == super::animals::ANIMAL_BED {
                    if w.block(p).id() == Some(super::animals::ANIMAL_BED) && !animal_beds.contains(&p) {
                        animal_beds.push(p);
                    }
                    continue;
                }
                if !super::blueprint::acts_as(&part.block).ends_with("_bed") {
                    continue;
                }
                if !w.block(p).id().is_some_and(|id| super::blueprint::acts_as(id).ends_with("_bed")) {
                    continue;
                }
                let seen = beds.iter().copied().find(|&b: &Pos| manhattan(b, p) <= 1);
                let bed = seen.unwrap_or(p);
                if seen.is_none() {
                    beds.push(p);
                }
                if work == Some(Work::Doctor) && !doctor_beds.contains(&bed) {
                    doctor_beds.push(bed);
                }
            }
        }
        self.rt.doctor_beds = doctor_beds;
        self.rt.medical_beds = medical_beds;
        self.rt.legacy_bed_claims = self.colonists.iter().filter_map(|c| c.bed).filter(|p| {
            w.block(*p).id().is_some_and(|id| id.starts_with("minecraft:") && id.ends_with("_bed"))
                && beds.iter().any(|b| manhattan(*b, *p) <= 1)
                && (!self.barred_bed(w, *p) || self.awaits_conversion(*p))
        }).collect();
        // Mod beds come first; vanilla beds in the claim are never homes, those outside it are a last choice.
        for &b in &beds {
            if !home_beds.contains(&b) && !self.barred_bed(w, b) && w.block(b).id().is_some_and(|id| { let id = super::blueprint::acts_as(id); id.starts_with("minecraft:") && id.ends_with("_bed") }) {
                home_beds.push(b);
            }
        }
        self.rt.bed_mates = home_beds.iter().filter(|h| w.block(**h).id().and_then(super::beds::definition).is_some_and(|d| d.size == 2))
            .filter_map(|&h| Some((h, super::beds::mate_head(w, h)?))).collect();
        self.rt.home_beds = home_beds;
        // Blast furnaces first: smiths prefer them.
        smelters.sort_by_key(|p| w.block(*p).id() != Some("minecraft:blast_furnace"));
        self.rt.beds = beds;
        self.rt.stations = stations;
        self.rt.smelters = smelters;
        self.rt.tables = tables;
        self.rt.slot_machines = slot_machines;
        self.rt.desks = desks;
        self.rt.fires = fires;
        self.rt.event_ground.blocks = self.tracked_event_blocks(w, &wanted, seen);
        self.rt.fight.bells = bells;
        self.rt.litter = litter;
        // FILTH-FL1
        self.adopt_filth();
        self.rt.art = art;
        self.rt.sculpt_tables = sculpt_tables;
        self.rt.benches = benches;
        self.rt.production = production;
        self.notice_misplaced_workstations();
        self.rt.graves = graves;
        self.rt.butcher_tables = butcher_tables;
        self.rt.animal_beds = animal_beds;
        self.rt.animal_big_beds = big_beds;
        self.rt.animal_spots = animal_spots;
        self.rt.feed_troughs = feed_troughs;
        self.rt.feeding_spots = feeding_spots;
        self.rt.wedding_spots = wedding_spots;
        self.rt.party_spots = party_spots;
        self.rt.comms.launch_tubes = launch_tubes;
        // TS3: ice boxes in the camp's radius are stockpile containers, whatever the zones say.
        self.sync_iceboxes(&iceboxes, w);
        self.rt.electric_freezers = electric_freezers.clone();
        for p in iceboxes.into_iter().chain(electric_freezers) {
            if !self.rt.stockpiles.contains(&p) && w.container(p).is_some() && !self.is_open_staging(p) {
                self.rt.stockpiles.push(p);
            }
        }
    }

    fn plan_builds(&mut self, w: &dyn World, board: &mut Vec<Job>, now: u64) {
        use super::construction::{self, Kind};
        let paused = std::mem::take(&mut self.rt.paused);
        let mut made = Counts::new();
        let mut build = Counts::new();
        let mut wanted = Counts::new();
        let mut soon: Vec<String> = Vec::new();
        let mut stages = Vec::new();
        self.release_stale_claims();
        self.rt.build_supply.clear();
        self.rt.demand.clear();
        self.rt.material_wait.retain(|_, items| {
            items.retain(|_, workers| {
                workers.retain(|_, until| self.rt.rules.task_queue && now < *until);
                !workers.is_empty()
            });
            !items.is_empty()
        });
        let mut packs = if self.rt.rules.task_queue && !self.orders.is_empty() { self.builder_packs(w, now) } else { HashMap::new() };
        self.rt.windowed.clear();
        let mut order_indices: Vec<usize> = (0..self.orders.len()).collect();
        order_indices.sort_by_key(|&o| (std::cmp::Reverse(self.orders[o].rank()), self.orders[o].id));
        let mut resumed_orders: Vec<(u32, Vec<String>)> = Vec::new();
        // A peer can hold or reserve the whole order without leaving a single
        // block for this worker. Share one snapshot across all interested workers.
        let mut sources: HashMap<u32, HashMap<String, Vec<Pos>>> = HashMap::new();
        for notice in self.rt.material_status.values() {
            let items = sources.entry(notice.order).or_default();
            for item in &notice.items { items.entry(item.clone()).or_default(); }
        }
        let mut stores: HashMap<Pos, Counts> = HashMap::new();
        let mut loose: HashMap<String, Vec<(Pos, u32)>> = HashMap::new();
        let mut ground_left: Option<HashMap<String, Vec<u32>>> = None;
        for o in order_indices {
            if self.orders[o].done {
                continue;
            }
            // REPAIR-RP4: no repair work beside a fire.
            if self.order_held(&self.orders[o]) {
                for i in self.drop_order_work(self.orders[o].id) {
                    self.colonists[i].status = line!("status.foundry_settlements.waiting_fire", "Waiting for the fire to go out");
                }
                self.orders[o].claimed_by = None;
                self.orders[o].claimed_hut = None;
                continue;
            }
            if self.orders[o].kind == Kind::Remove {
                let (id, before) = (self.orders[o].id, board.len());
                self.plan_remove(o, w, board, now);
                if board.len() - before >= PLACE_WINDOW {
                    self.rt.windowed.insert(id);
                }
                continue;
            }
            // The site is dug clear before the blocks go up, as MineColonies' builders do.
            let mut survey = self.survey(&self.orders[o], w);
            if let Some(blocked) = survey.blocked.take() {
                self.pause_order(o, blocked, &paused);
                continue;
            }
            let dig_started = (survey.dig.len() as u32) < self.orders[o].clear_total;
            self.orders[o].clear_total = self.orders[o].clear_total.max(survey.dig.len() as u32);
            self.orders[o].fill_total = self.orders[o].fill_total.max(survey.fill.len() as u32);
            let order = &self.orders[o];
            let mut pending = Vec::new();
            let mut unloaded = survey.unloaded;
            let mut turned = Vec::new();
            for (i, part) in order.blueprint.parts.iter().enumerate() {
                match w.block(order.part_pos(i)) {
                    BlockView::Unloaded => unloaded = true,
                    BlockView::Block { id, .. } if blueprint::stands(w, order.part_pos(i), &id, &part.block) || self.cable_here(order.part_pos(i), &id) => {
                        if order.ghosts && self.still_turned(w, order.part_pos(i)) {
                            turned.push(i);
                        }
                    }
                    _ => pending.push(i),
                }
            }
            // Snow settling on a finished roof doesn't keep the order open.
            if pending.is_empty() {
                survey.dig.retain(|p| w.block(*p).id() != Some("minecraft:snow"));
            }
            let mut order_items: Vec<(String, u32)> = Vec::new();
            let mut add_need = |item: &str, count: u32| {
                if let Some(slot) = order_items.iter_mut().find(|(k, _)| k == item) {
                    slot.1 += count;
                } else {
                    order_items.push((item.to_owned(), count));
                }
            };
            let dug: Vec<String> = survey.dig.iter().filter_map(|p| w.block(*p).id().map(str::to_owned)).collect();
            let returns = super::site::dig_returns(&dug);
            let staging_pos = order.staging.filter(|s| w.container(*s).is_some());
            let staged_now = staging_pos.and_then(|s| w.container(s)).unwrap_or_default();
            let claimed_cargo = if self.rt.rules.task_queue {
                packs.remove(&order.id).unwrap_or_default()
            } else {
                order.claimed_by.map(|cid| w.cargo(cid)).unwrap_or_default()
            };
            let mut stock_order = self.supply_containers(w);
            let origin = order.origin;
            stock_order.sort_by_key(|&p| manhattan(p, origin));
            if let Some(items) = sources.get_mut(&order.id) {
                if let Some(p) = staging_pos { stores.entry(p).or_insert_with(|| staged_now.clone()); }
                for &p in stock_order.iter().chain(staging_pos.iter()) {
                    let counts = stores.entry(p).or_insert_with(|| self.contents(w, p).unwrap_or_default());
                    for (item, positions) in items.iter_mut() {
                        if counts.get(item).copied().unwrap_or(0) > 0 { positions.push(p); }
                    }
                }
            }
            // Dug stone covers the ground fill that dirt can't.
            let (fill_dirt, fill_stone) = {
                let have = |item: &str| {
                    let back = returns.iter().find(|(k, _)| k == item).map_or(0, |r| r.1);
                    let stock: u32 = stock_order.iter().map(|&p| self.available(w, p, item)).sum();
                    back + stock + staged_now.get(item).copied().unwrap_or(0) + claimed_cargo.get(item).copied().unwrap_or(0)
                };
                let parts_stone = pending.iter().filter(|&&i| order.blueprint.parts[i].item == super::site::FILL_STONE).count() as u32;
                super::site::fill_split(survey.fill.len() as u32, have(super::site::FILL_BLOCK), have(super::site::FILL_STONE).saturating_sub(parts_stone))
            };
            let fill_needs = [(super::site::FILL_BLOCK, fill_dirt), (super::site::FILL_STONE, fill_stone)];
            for (item, n) in fill_needs {
                if n > 0 {
                    add_need(item, n);
                }
            }
            for &i in &pending {
                add_need(&order.blueprint.parts[i].item, 1);
            }
            let remaining = self.rt.rules.task_queue.then(|| order_items.iter().cloned().collect::<Counts>());
            let order_items = super::site::net_needs(order_items, &returns);
            let mut order_reserved: Vec<(Pos, String, u32)> = Vec::new();
            let mut order_missing: Vec<(String, u32)> = Vec::new();
            let mut ready_items: Vec<String> = Vec::new();
            for (item, total) in order_items {
                let staged_n = staged_now.get(&item).copied().unwrap_or(0);
                let carried_n = claimed_cargo.get(&item).copied().unwrap_or(0);
                let inflight_n: u32 = self
                    .colonists
                    .iter()
                    .filter_map(|c| c.task.as_ref())
                    .filter(|t| {
                        let mine = |k: &JobKey| matches!(k, JobKey::Deliver { order: id, .. } | JobKey::Place { order: id, .. } | JobKey::Fill { order: id, .. } if *id == order.id);
                        matches!(&t.kind, TaskKind::Job(k) if mine(k)) || t.extra.iter().any(mine)
                    })
                    .flat_map(|t| t.reserved.iter().filter(|r| r.1 == item).map(|r| r.2))
                    .sum();
                let mut left = total.saturating_sub(staged_n + carried_n + inflight_n);
                let mut got = 0u32;
                for &p in &stock_order {
                    if left == 0 {
                        break;
                    }
                    let avail = match stores.get(&p) {
                        Some(counts) => self.unreserved_at(p, &item, None, || counts.get(&item).copied().unwrap_or(0)),
                        None => self.available(w, p, &item),
                    };
                    if avail == 0 {
                        continue;
                    }
                    let take = avail.min(left);
                    order_reserved.push((self.pool(p), item.clone(), take));
                    left -= take;
                    got += take;
                }
                // Stacks lying on a stockpile zone count too, whole (a pickup takes the whole entity); scanned only when short.
                if left > 0 {
                    let stacks = ground_left.get_or_insert_with(|| {
                        let mut by_item: HashMap<String, Vec<u32>> = HashMap::new();
                        self.with_ground(w, |ground| ground.iter().for_each(|l| if l.count <= FETCH_STACK {
                            by_item.entry(l.item.clone()).or_default().push(l.count);
                            if !sources.is_empty() { loose.entry(l.item.clone()).or_default().push((block_of(l.pos), l.count)); }
                        }));
                        by_item
                    });
                    if let Some(stack) = stacks.get_mut(&item) {
                        while left > 0 {
                            let Some(n) = stack.pop() else { break };
                            let take = n.min(left);
                            left -= take;
                            got += take;
                        }
                    }
                }
                if staged_n + got > 0 {
                    if let Some(waiting) = self.rt.material_wait.get_mut(&order.id) {
                        if waiting.remove(&item).is_some() { self.rt.dispatch_now = true; }
                    }
                }
                if staged_n + carried_n + inflight_n + got > 0 {
                    ready_items.push(item.clone());
                }
                if left > 0 {
                    order_missing.push((item, left));
                }
            }
            let holding = super::site::keeps_standing(order.clear, dig_started, &order_missing);
            if holding && self.rt.held_notice.insert(order.id) {
                if let Some(line) = super::build_supply::needs_line(&order_missing) {
                    self.rt.notices.push(line);
                }
            }
            if !holding {
                self.rt.held_notice.remove(&order.id);
            }
            let clearing = !holding && self.plan_clearing(order, &survey, w, board);
            // The first loads reach the staging chest before the first block goes up.
            let started = pending.len() < order.blueprint.parts.len() || (survey.fill.len() as u32) < order.fill_total;
            let first_load = |item: &str| {
                let failing = self.rt.backoff.keys().any(|k| matches!(k, JobKey::Deliver { order: id, item: i, .. } if *id == order.id && i == item));
                let haulers = self.colonists.iter().any(|c| c.priorities.get(Work::Haul).is_some() && order.claimed_by != Some(c.id))
                    && !order.claimed_by.is_some_and(|c| self.hut_terminal(c).is_some());
                super::site::first_load_wait(staging_pos.is_some(), haulers, started, staged_now.get(item).copied().unwrap_or(0), order_reserved.iter().any(|r| r.1 == item), failing)
            };
            let fill_hold: Vec<String> = fill_needs.iter().filter(|(i, n)| *n > 0 && first_load(i)).map(|(i, _)| (*i).to_owned()).collect();
            let filling = !holding && !clearing && self.plan_fill(order, &survey, fill_stone, &fill_hold, board);
            for &i in &turned {
                let pos = order.part_pos(i);
                board.push(Job { key: JobKey::Place { order: order.id, part: i as u32 }, at: pos, urgent: order.urgent, detail: Detail::Turn { pos } });
            }
            if pending.is_empty() && turned.is_empty() && survey.dig.is_empty() && survey.fill.is_empty() && !unloaded {
                self.complete(o, now);
                continue;
            }
            // Parts with something beside them first: a floating part waits for what holds it up.
            let held = |i: usize| {
                let p = order.part_pos(i);
                [[0, -1, 0], [0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]].iter().any(|d| matches!(w.block([p[0] + d[0], p[1] + d[1], p[2] + d[2]]), BlockView::Block { .. }))
            };
            // B3: only the current stage's parts are on the board (a torch never goes up before its wall);
            // sand and gravel last and bottom-up, then the parts with a neighbour first.
            let manual = self.builder_manual(order);
            // A part no builder can walk to waits, so the later stages and the window go on.
            let mut open = pending.clone();
            open.retain(|&i| !self.no_builder_reaches(order.claimed_by, order.part_pos(i)));
            let mut visible = construction::visible_parts(order, if open.is_empty() { &pending } else { &open }, manual);
            let later_stage = visible.len() < pending.len();
            if !self.rt.rules.task_queue || !(clearing || filling || holding) {
                visible.sort_by_key(|&i| construction::order_key(order, i, manual, held(i)));
            }
            let stage = if clearing {
                Some(construction::Stage::Clear)
            } else if filling {
                Some(construction::Stage::Fill)
            } else {
                construction::current_stage(order, &pending)
            };
            if let Some(stage) = stage {
                stages.push((o, stage));
            }
            // The blocks wait for clearing and filling.
            if clearing || filling || holding {
                visible.clear();
            }
            // With a material short, the parts that can be finished go first; the rest wait for stock.
            let short = |i: usize| order_missing.iter().any(|(m, _)| *m == order.blueprint.parts[i].item);
            if visible.iter().any(|&i| !short(i) || ready_items.contains(&order.blueprint.parts[i].item)) {
                visible.retain(|&i| !short(i) || ready_items.contains(&order.blueprint.parts[i].item)
                    || self.material_delayed(order.id, &order.blueprint.parts[i].item)
                    || blueprint::made(&order.blueprint.parts[i].item).is_some());
            }
            let walls = construction::wall_holds(order, &pending, &order_missing, manual);
            visible.retain(|i| !walls.contains(i) && !first_load(&order.blueprint.parts[*i].item));
            // A part that just failed waits without holding a place in the window, so a few that can't be
            // done for now don't stop the rest (it stays listed, with its reason).
            let delayed = self.rt.material_wait.get(&order.id).filter(|_| self.rt.rules.task_queue);
            let waiting = |i: &usize| self.rt.backoff.contains_key(&JobKey::Place { order: order.id, part: *i as u32 })
                || delayed.is_some_and(|items| items.contains_key(&order.blueprint.parts[*i].item));
            // Blocks a builder holds in its queue stay listed and don't use up the window.
            let queued = self.queued_keys();
            let held_ahead = |i: &usize| queued.contains(&JobKey::Place { order: order.id, part: *i as u32 });
            let held_back = later_stage
                || survey.dig.len() > PLACE_WINDOW
                || survey.fill.len() > PLACE_WINDOW
                || ((clearing || filling) && !pending.is_empty())
                || visible.iter().filter(|i| !waiting(i) && !held_ahead(i)).nth(PLACE_WINDOW).is_some();
            if held_back {
                self.rt.windowed.insert(order.id);
            }
            let window = visible.iter().filter(|i| held_ahead(i)).chain(visible.iter().filter(|i| !waiting(i) && !held_ahead(i)).take(PLACE_WINDOW)).chain(visible.iter().filter(|i| waiting(i) && (!self.rt.rules.task_queue || !held_ahead(i))).take(PLACE_WINDOW));
            for &i in window {
                let key = JobKey::Place { order: order.id, part: i as u32 };
                let attempt = self.rt.attempts.get(&key).copied().unwrap_or(0);
                let part = &order.blueprint.parts[i];
                board.push(Job {
                    at: order.part_pos(i),
                    urgent: order.urgent,
                    detail: Detail::Place {
                        pos: order.part_pos(i),
                        item: part.item.clone(),
                        block: part.block.clone(),
                        yaw: part.yaw(order.rot),
                        stand: order.stand(i, attempt),
                        props: blueprint::rotate_props(&part.props, order.rot),
                    },
                    key,
                });
            }
            if let Some(remaining) = remaining {
                let mut next = Vec::new();
                let mut load = Counts::new();
                let mut room = super::trip_load::FULL;
                for (item, n) in fill_needs {
                    if n > 0 {
                        next.push(item.to_owned());
                        load.insert(item.to_owned(), n.min(room));
                        room = room.saturating_sub(n);
                    }
                }
                for &part in &visible {
                    let item = &order.blueprint.parts[part].item;
                    if !next.contains(item) { next.push(item.clone()); }
                    if room > 0 {
                        *load.entry(item.clone()).or_default() += 1;
                        room -= 1;
                    }
                }
                self.rt.demand.insert(order.id, super::build_supply::Demand { remaining, next, load });
            }
            // The materials in the order they will be wanted: this stage's, then the rest.
            for (item, n) in fill_needs {
                if n > 0 && !soon.iter().any(|s| s == item) {
                    soon.push(item.to_owned());
                }
            }
            for &i in visible.iter().chain(&pending) {
                let item = &order.blueprint.parts[i].item;
                if !soon.contains(item) {
                    soon.push(item.clone());
                }
            }
            // Blocks the builders make themselves (timber frame, shingles), for `plan_materials`.
            for (item, n) in fill_needs {
                if n > 0 {
                    *build.entry(item.to_owned()).or_default() += n;
                    *wanted.entry(item.to_owned()).or_default() += n;
                }
            }
            for &i in &pending {
                let item = &order.blueprint.parts[i].item;
                *build.entry(item.clone()).or_default() += 1;
                *wanted.entry(item.clone()).or_default() += 1;
                if blueprint::made(item).is_some() {
                    *made.entry(item.clone()).or_default() += 1;
                }
            }
            let order_id = order.id;
            // Deliveries: what pending parts need, less what's staged, carried or on the way. A staging
            // spot with no container takes none: builders then fetch from stock themselves.
            // A networked hut's builder takes from the network, so no hauler carries for it.
            let networked = order.claimed_by.is_some_and(|c| self.hut_terminal(c).is_some());
            if let Some(staging) = staging_pos {
                let mut need = Counts::new();
                for (item, n) in fill_needs {
                    if n > 0 {
                        *need.entry(item.to_owned()).or_default() += n;
                    }
                }
                for i in construction::stocking_parts(order, &pending, manual) {
                    *need.entry(order.blueprint.parts[i].item.clone()).or_default() += 1;
                }
                for (item, n) in &staged_now {
                    if let Some(b) = build.get_mut(item) {
                        *b = b.saturating_sub(*n);
                    }
                }
                for (item, n) in need {
                    // A digger keeps its load while it works, eats or sleeps, so that is not on its way to the site.
                    let kept = |k: &TaskKind| matches!(k, TaskKind::Sleep | TaskKind::Eat | TaskKind::Job(JobKey::Dig { .. } | JobKey::MineSet { .. } | JobKey::Chop { .. }));
                    let carried: u32 = (0..self.colonists.len())
                        .filter(|&i| self.can_bring(i) && !self.colonists[i].task.as_ref().is_some_and(|t| kept(&t.kind)))
                        .map(|i| w.cargo(self.colonists[i].id).get(&item).copied().unwrap_or(0)).sum();
                    let incoming: u32 = self
                        .colonists
                        .iter()
                        .filter_map(|c| c.task.as_ref())
                        .filter(|t| {
                            let mine = |k: &JobKey| matches!(k, JobKey::Deliver { order: id, item: i, .. } if *id == order.id && *i == item);
                            matches!(&t.kind, TaskKind::Job(k) if mine(k)) || t.extra.iter().any(mine)
                        })
                        .flat_map(|t| t.reserved.iter().filter(|r| r.1 == item).map(|r| r.2))
                        .sum();
                    let pack = super::mobs::pack::bound_for(self, staging, &item);
                    let mut deficit = n.saturating_sub(staged_now.get(&item).copied().unwrap_or(0) + carried + incoming + pack);
                    let mut batch = 0;
                    while !networked && deficit > 0 && batch < 3 {
                        let count = deficit.min(super::jobs::HAUL_STACK);
                        board.push(Job {
                            key: JobKey::Deliver { order: order.id, item: item.clone(), batch },
                            at: staging,
                            urgent: order.urgent,
                            detail: Detail::Deliver { item: item.clone(), count, to: staging },
                        });
                        deficit -= count;
                        batch += 1;
                    }
                }
            }
            self.rt.build_supply.set_order(order_id, order_reserved, order_missing);
            if !ready_items.is_empty() {
                resumed_orders.push((order_id, ready_items));
            }
        }
        // Resume waiting orders immediately when needed materials arrive in stock.
        for (oid, items) in resumed_orders {
            let before = self.rt.backoff.len();
            self.rt.backoff.retain(|k, (_, reason)| {
                let is_order = matches!(k, JobKey::Place { order, .. } | JobKey::Fill { order, .. } | JobKey::Deliver { order, .. } if *order == oid);
                !(is_order && matches!(reason, Reason::WaitingFor(item) if items.iter().any(|r| r == item)))
            });
            if self.rt.backoff.len() < before {
                self.rt.dispatch_now = true;
            }
        }
        for (o, stage) in stages {
            self.orders[o].stage = stage;
        }
        // REPAIR-RP4: a finished repair leaves no order behind (indexes above are done with).
        self.orders.retain(|o| !(o.ghosts && o.done));
        self.rt.made_need = made;
        self.rt.build_wanted = wanted;
        self.rt.build_next = soon;
        // Use the final reservations. A worker can use its order's allocation
        // but never an active task's withdrawal or another order's allocation.
        for (&order, items) in &mut sources {
            for (item, positions) in items {
                positions.retain(|p| self.unreserved_at(*p, item, Some(order), || stores[p][item]) > 0);
            }
        }
        if !sources.is_empty() && ground_left.is_none() {
            self.with_ground(w, |stacks| {
                for l in stacks.iter().filter(|l| l.count <= FETCH_STACK) {
                    loose.entry(l.item.clone()).or_default().push((block_of(l.pos), l.count));
                }
            });
        }
        // What builders carry counts as had.
        for c in &mut self.colonists {
            let cargo = w.cargo(c.id);
            if let Some(notice) = self.rt.material_status.get_mut(&c.id) {
                let demand = self.rt.demand.get(&notice.order);
                let items = sources.get(&notice.order);
                let room = BUILDER_LOAD.saturating_sub(cargo.values().sum()).max(1);
                let id = c.id;
                let accessible = |p: &Pos| !self.rt.no_path.contains_key(&(id, *p)) && !self.rt.reach.blocks(id, *p);
                if !notice.refresh(c, |item| {
                    demand.and_then(|d| d.remaining.get(item)).is_some_and(|&n| n > 0)
                        && cargo.get(item).copied().unwrap_or(0) == 0
                        && !items.and_then(|by_item| by_item.get(item)).is_some_and(|ps| ps.iter().any(accessible))
                        && !loose.get(item).is_some_and(|stacks| stacks.iter().any(|(p, n)| *n <= room && accessible(p)))
                }) {
                    self.rt.material_status.remove(&c.id);
                }
            }
            for (item, n) in cargo {
                if let Some(b) = build.get_mut(&item) {
                    *b = b.saturating_sub(n);
                }
            }
        }
        build.retain(|_, n| *n > 0);
        self.rt.build_need = build;
    }

    /// Debug: the id of the open (unfinished) order whose plot centre is nearest `at` (horizontally).
    /// A finished order's jobs leave the board and whoever is on one stops: a clear planned before the
    /// building went up would break it.
    pub(super) fn drop_order_work(&mut self, id: u32) -> Vec<usize> {
        let mut stopped = Vec::new();
        let of = |k: &JobKey| matches!(k, JobKey::Place { order, .. } | JobKey::Clear { order, .. } | JobKey::Fill { order, .. } | JobKey::Deliver { order, .. } if *order == id);
        for i in 0..self.colonists.len() {
            if self.colonists[i].task.as_ref().is_some_and(|t| matches!(&t.kind, TaskKind::Job(k) if of(k))) {
                self.abort(i);
                self.colonists[i].status = idle();
                stopped.push(i);
            }
        }
        self.rt.board.retain(|j| !of(&j.key));
        stopped
    }

    pub fn nearest_open_order(&self, at: [f64; 3]) -> Option<u32> {
        let dist = |o: &&BuildOrder| {
            let (a, b) = o.plot();
            let c = [(a[0] + b[0]) as f64 / 2.0, (a[2] + b[2]) as f64 / 2.0];
            (c[0] - at[0]).powi(2) + (c[1] - at[2]).powi(2)
        };
        self.orders.iter().filter(|o| !o.done).min_by(|a, b| dist(a).total_cmp(&dist(b))).map(|o| o.id)
    }

    /// Debug: finishes order `id` the way its last placed block does (`plan_builds`): the building is
    /// done, and a hut is registered, or upgraded to its tier. False for an unknown or finished order.
    pub fn finish_order(&mut self, id: u32, now: u64) -> bool {
        let Some(o) = self.orders.iter().position(|o| o.id == id && !o.done) else { return false };
        self.complete(o, now);
        self.orders.retain(|o| !(o.ghosts && o.done));
        self.rt.last_plan = None;
        true
    }

    fn remember_built(&mut self, order: &BuildOrder, now: u64) {
        for id in &order.builders {
            if let Some(i) = self.index(*id) {
                self.colonists[i].memory.record(now, EventKind::Built { what: order.blueprint.name.replace('_', " ") });
            }
        }
    }

    /// An order's building stands: its builders remember it, and a hut becomes (or upgrades) a workplace.
    pub(super) fn complete(&mut self, o: usize, now: u64) {
        self.orders[o].done = true;
        let done_id = self.orders[o].id;
        self.rt.build_supply.release_order(done_id);
        self.forget_demand(done_id);
        self.drop_order_work(done_id);
        let order = self.orders[o].clone();
        // REPAIR-RP4: a repair settles only its own cells: no workplace, no chronicle line.
        if order.ghosts {
            for i in 0..order.blueprint.parts.len() {
                self.settle_ghost(order.part_pos(i));
            }
            self.remember_built(&order, now);
            return;
        }
        self.rt.queue_order_done = true;
        // REPAIR-RP1: what was missing is built anew (or the building is gone).
        self.clear_damage(Some(order.origin));
        if order.kind == super::construction::Kind::Remove {
            self.finish_remove(&order);
            return;
        }
        self.remember_built(&order, now);
        self.chronicle_add(super::chronicle::What::Built, order.blueprint.name.replace('_', " "), now);
        let Some((work, tier)) = order.blueprint.workplace() else { return };
        let station = order.blueprint.station().map(|s| order.at(s)).unwrap_or(order.origin);
        let spots: Vec<(Pos, u8)> = order.blueprint.graves.iter().map(|(p, f)| (order.at(*p), (f + order.rot) % 4)).collect();
        if let Some(wp) = self.workplaces.iter_mut().find(|p| p.upgrading == Some(order.id)) {
            if !spots.is_empty() {
                self.grave_spots.insert(wp.id, spots);
            }
            wp.tier = tier;
            wp.upgrading = None;
            wp.station = station;
            wp.style = order.blueprint.style.clone();
            return;
        }
        if self.workplaces.iter().any(|p| p.origin == order.origin && p.work == work) {
            return;
        }
        let id = self.next();
        // A hut other than its work's own keeps its building id (its upgrades are that building's levels).
        let building = order.blueprint.building_id().filter(|b| b != work.building()).unwrap_or_default();
        if !spots.is_empty() {
            self.grave_spots.insert(id, spots);
        }
        self.workplaces.push(Workplace { id, work, tier, origin: order.origin, rot: order.rot, station, upgrading: None, style: order.blueprint.style.clone(), building });
        if super::mine_ask::is_mining_site(self.workplaces.last().unwrap().building_id()) {
            super::mine_ask::staff_new_site(self, id);
        }
    }

    fn plan_farms(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        if !self.zones.iter().any(|z| z.kind == ZoneKind::Farm) {
            return;
        }
        let mut seeds: Vec<&'static str> = CROPS
            .iter()
            .map(|(s, _)| *s)
            .filter(|s| self.stock(w, s) > 0 || self.colonists.iter().any(|c| w.cargo(c.id).contains_key(*s)))
            .collect();
        if seeds.is_empty() {
            seeds.push(CROPS[0].0);
        }
        for z in self.zones.iter().filter(|z| z.kind == ZoneKind::Farm) {
            let sky = w.climate_at(z.min).map(|c| (Sky::of(self, w.time(), Some(c)), c.day_time));
            for p in z.cells() {
                match w.block(p) {
                    BlockView::Block { id, .. } if id == "minecraft:farmland" || BedKind::of(&id) != BedKind::Ground => {
                        let above = [p[0], p[1] + 1, p[2]];
                        let bed = BedKind::of(&id);
                        match w.block(above) {
                            BlockView::Air if bed == BedKind::Basin && !self.rt.greenhouse.basins.contains(&p) => {}
                            BlockView::Air => {
                                if let Some(seed) = self.seed_at(w, above, bed, &seeds, sky.as_ref()) {
                                    board.push(Job {
                                        key: JobKey::Plant { pos: p },
                                        at: p,
                                        urgent: false,
                                        detail: Detail::Plant { seed: seed.to_owned() },
                                    });
                                }
                            }
                            // The zone wand marks the soil only: the crop on it belongs to the zone too.
                            BlockView::Block { id, mature: true } if above[1] > z.max[1] && CROPS.iter().any(|(_, c)| *c == id) => {
                                board.push(Job { key: JobKey::Harvest { pos: above }, at: above, urgent: false, detail: Detail::Harvest });
                            }
                            _ => {}
                        }
                    }
                    BlockView::Block { id, .. } if (id == "minecraft:dirt" || id == "minecraft:grass_block") => {
                        if w.block([p[0], p[1] + 1, p[2]]) == BlockView::Air {
                            board.push(Job { key: JobKey::Till { pos: p }, at: p, urgent: false, detail: Detail::Till });
                        }
                    }
                    BlockView::Block { id, mature: true } if CROPS.iter().any(|(_, c)| *c == id) => {
                        board.push(Job { key: JobKey::Harvest { pos: p }, at: p, urgent: false, detail: Detail::Harvest });
                    }
                    _ => {}
                }
            }
        }
    }

    pub(crate) fn plan_cooking(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        let jelly_cook = super::infest::jelly::cook_recipe();
        let meals = self.cooked_meals(w);
        let stock_items = self.stock_places().flat_map(|p| self.contents(w, p).unwrap_or_default().into_keys()).collect::<std::collections::BTreeSet<_>>();
        let is_prior_input = |item: &str| COOKABLE.iter().any(|(raw, _)| *raw == item) || jelly_cook.iter().any(|(raw, _)| *raw == item);
        let is_cooked_output = |item: &str| COOKABLE.iter().chain(jelly_cook.iter()).any(|(_, cooked)| *cooked == item);
        let mut candidates = COOKABLE.iter().map(|(raw, _)| (*raw).to_owned()).chain(jelly_cook.iter().map(|(raw, _)| (*raw).to_owned())).collect::<Vec<_>>();
        candidates.extend(stock_items.iter().filter(|item| super::nutrition(item).is_some() || super::perish::is_food(item)).cloned());
        let mut seen = std::collections::BTreeSet::new();
        candidates.retain(|item| seen.insert(item.clone()));
        candidates.truncate(super::work::MAX_FURNACE_RECIPE_INPUTS);
        let mut recipe_cache = std::collections::HashMap::new();
        for &station in &self.rt.stations {
            let Some(inside) = w.container(station) else { continue };
            let block = w.block(station);
            let block_id = block.id();
            let slots = w.furnace_slots(station);
            let finished = match &slots {
                Some(s) => s.output.as_ref().filter(|(i, _)| !self.rt.smelters.contains(&station) || super::nutrition(i).is_some() || super::perish::is_food(i)).map(|(i, n)| (i, n)),
                None => inside.iter().find(|(i, _)| !FUELS.contains(&i.as_str()) && is_cooked_output(i)).map(|(i, n)| (i, n)),
            };
            if let Some((out, &n)) = finished {
                board.push(Job {
                    key: JobKey::CookUnload { station },
                    at: station,
                    urgent: false,
                    detail: Detail::CookUnload { output: out.clone(), count: n },
                });
                continue;
            }
            let loaded = match &slots {
                Some(s) => s.input.is_some() || s.output.is_some(),
                None => inside.keys().any(|item| {
                    !FUELS.contains(&item.as_str())
                        && (super::work::is_ore(item) || is_prior_input(item) || super::furnace_orders::accepts(w, block_id, item, &mut recipe_cache) || super::nutrition(item).is_some() || super::perish::is_food(item))
                }),
            };
            if meals >= self.meal_target || loaded || board.iter().any(|j| matches!(j.key, JobKey::CookLoad { station: s } | JobKey::SmeltLoad { station: s } if s == station)) {
                continue;
            }
            let raw = candidates.iter().find_map(|item| {
                if self.stock(w, item) == 0 || self.seed_spare(w, item) == 0 { return None; }
                let recipe = super::work::cooking_recipe_cached(w, block_id, item, &mut recipe_cache)
                    .or_else(|| COOKABLE.iter().copied().chain(jelly_cook).find(|(raw, _)| *raw == item.as_str()).map(|(_, output)| super::Recipe { inputs: vec![(item.clone(), 1)], output: output.to_owned(), count: 1, execution: None }))?;
                (is_cooked_output(&recipe.output) && super::nutrition(&recipe.output).is_some() && !self.diet.forbids(&recipe.output) && self.bill_standing(&recipe.output).is_none()).then_some(item.clone())
            });
            let fuel = FUELS.iter().find(|f| self.stock(w, f) > 0 || inside.contains_key(**f));
            if let (Some(raw), Some(fuel)) = (raw, fuel) {
                board.push(Job {
                    key: JobKey::CookLoad { station },
                    at: station,
                    urgent: false,
                    detail: Detail::CookLoad { raw, fuel: (*fuel).to_owned() },
                });
            }
        }
    }

    // ---------------------------------------------------------------- colonists

    fn step(&mut self, i: usize, w: &mut dyn World, now: u64, dt: f32, observed_tick: bool, claim: &super::claims::Claim) {
        if let Some(post) = self.caravan_battle_post(i) {
            self.caravan_battle_step(i, w, post, now);
            return;
        }
        if self.colonist_away_on_caravan(i) {
            self.colonists[i].status = line!("status.foundry_settlements.on_caravan", "On caravan");
            return;
        }
        if self.colonist_away_on_pvp(i) {
            super::pvp_battle::step(self, i, w, now);
            return;
        }
        let id = self.colonists[i].id;
        self.queue_guard(i, &*w);
        let Some(pos) = w.colonist_pos(id) else {
            self.cancel_draw(self.colonists[i].uuid);
            // Not loaded: keep what it meant to do, release its claims so others can work; its cargo
            // stays with its entity.
            if let Some(task) = &self.colonists[i].task {
                if let TaskKind::Job(key) = &task.kind {
                    self.colonists[i].intent = Some(key.clone());
                    self.colonists[i].memory.record(now, EventKind::Suspended);
                }
                self.abort(i);
                self.colonists[i].status = Reason::Unloaded.line();
            }
            return;
        };
        if observed_tick && claim.holds(block_of(pos)) && !self.rt.body_dead.contains(&id) && self.colonists[i].prisoner.is_none() {
            self.colonists[i].title_progress.survive_tick(now / 24_000);
        }
        if let Some(key) = self.colonists[i].intent.take() {
            if !matches!(self.colonists[i].order, Some(DirectOrder::MoveTo(_))) {
                self.colonists[i].order = Some(DirectOrder::Prioritize(key));
            }
            self.colonists[i].memory.record(now, EventKind::Resumed);
            if self.colonists[i].status == Reason::Unloaded.line() {
                self.colonists[i].status = idle();
            }
        }
        {
            let base_hunger = super::food::hunger_per_tick(&self.rt.rules);
            let c = &mut self.colonists[i];
            let hunger = base_hunger * c.hunger_mult();
            c.drain_hunger(hunger * dt);
            c.tick_hunger_effect(dt as u32);
            let bed_rate = c.sickbed.or_else(|| super::bed_convert::sleep_bed(c)).or(c.bed).and_then(|p| w.block(p).id().and_then(super::beds::definition).map(|b| b.rest_speed)).unwrap_or(1.0);
            let rest = REST_PER_TICK * traits::rest_mult(&c.traits) * bed_rate;
            c.rest = if c.asleep { (c.rest + rest * dt).min(FULL) } else { (c.rest - TIRE_PER_TICK * c.tire_mult() * dt).max(0.0) };
        }
        // RC1: prisoners, wardens on a round and carriers are driven by the prison (`jail_tick`).
        if self.jail_busy(i) {
            return;
        }
        // BP1: a downed colonist lies down where a bed is; C-downed-colonists carries them there, and one
        // left alone crawls (`crawl.rs`).
        if self.rescue_downed(i, w, pos, now) {
            return;
        }
        // One still down here lies in a bed, and stays in it until it can walk.
        let down = self.rt.downed.contains(&id);
        // AI2: out of any hole, pit or closed room, task or not.
        if !down && self.escape_step(i, w, pos, now) {
            return;
        }
        // MB1: a mental break ignores work, needs and threats until it ends.
        if !down && self.mind_step(i, w, pos, now) {
            self.undraft(i);
            return;
        }
        // #192: the drafted do nothing but what they are told.
        if !down && self.colonists[i].drafted {
            self.draft_step(i, w, pos, now);
            return;
        }
        if !down && self.brawl_step(i, w, pos, now) {
            return;
        }
        if let Some(leader) = self.caravan_leader(i).filter(|_| !down) {
            self.escort_step(i, w, pos, leader, now);
            return;
        }
        self.rec_step(i, w, pos, now, dt);
        self.safety(i, w, pos, now);
        // RAIDS R5: a civilian shelters at home during a raid (it still fights when cornered).
        if !down && super::defence::shelter(self, i, w, now) {
            self.run_stage(i, w, pos, now);
            return;
        }
        if !down && super::areas::come_back(self, i, w, pos, now) {
            self.run_stage(i, w, pos, now);
            return;
        }
        if self.colonists[i].order.is_some() && std::mem::take(&mut self.colonists[i].asleep) {
            let _ = w.sleep(id, None);
        }
        self.schedule_step(i, w);
        let at_work = self.hour_kind(i, w) == super::schedule::HourKind::Work;
        let kind = self.colonists[i].task.as_ref().map(|t| t.kind.clone());
        let busy_defending = matches!(kind, Some(TaskKind::Flee) | Some(TaskKind::Job(JobKey::Defend { .. })));
        // Needs preempt work: starving first, then night.
        // A colonist on routine work eats at HUNGRY too: a builder never idle would otherwise wait for STARVING.
        let routine = !at_work && matches!(&kind, Some(TaskKind::Job(key)) if !super::fire_fighting::is_fire_work(key));
        let hungry = self.colonists[i].hunger < STARVING || (self.colonists[i].hunger < HUNGRY && (kind.is_none() || routine));
        if hungry && !down && !busy_defending && !matches!(kind, Some(TaskKind::Eat)) {
            if let Some(task) = self.plan_eat(i, w, now) {
                if std::mem::take(&mut self.colonists[i].asleep) {
                    let _ = w.sleep(id, None);
                }
                self.abort(i);
                self.colonists[i].task = Some(task);
                self.colonists[i].status = line!("status.foundry_settlements.eating", "Eating");
            } else if kind.is_none() {
                // Waiting to try a walk again: the camp has food.
                let waiting = self.rt.eat_retry.get(&id).is_some_and(|&until| now < until);
                self.colonists[i].status = if waiting { Reason::NoPath } else { Reason::NoFood }.line();
            }
        }
        let kind = self.colonists[i].task.as_ref().map(|t| t.kind.clone());
        let guarding = self.colonists[i].hired == Some(Work::Guard) && (self.rt.threats.iter().any(|t| !self.rt.reach.harmless.contains(&t.handle)) || super::defence::guard_up(self, i));
        let bedtime = self.bedtime(i, w);
        // A rescue, a fire, an operation, a wedding, tending someone in danger or fetching a last elixir is finished before bed.
        let emergency = match &kind {
            Some(TaskKind::Job(k)) if matches!(k, JobKey::Operate { .. }) || self.emergency_job(i, k) => true,
            _ => self.fight_holds(i) || self.gathering_holds(i) || self.fetches_last_elixir(i, now),
        };
        let ordered = matches!(self.colonists[i].order, Some(DirectOrder::MoveTo(_))) || matches!(kind, Some(TaskKind::Order));
        let sleep_wait = self.rt.sleep_retry.get(&id).is_some_and(|&until| now < until);
        if bedtime && !self.colonists[i].asleep && !sleep_wait && !guarding && !busy_defending && !emergency && !ordered && !matches!(kind, Some(TaskKind::Sleep) | Some(TaskKind::Eat)) && !self.finishes_group(i, &*w, pos, now) {
            match self.plan_sleep(i, now) {
                Some(task) => {
                    self.abort(i);
                    self.colonists[i].task = Some(task);
                    self.colonists[i].status = line!("status.foundry_settlements.going_to_bed", "Going to bed");
                }
                None if kind.is_none() => self.colonists[i].status = Reason::NoBed.line(),
                None => {}
            }
        }
        if !bedtime {
            self.rt.sleep_retry.remove(&id);
            self.rt.bed_wait.remove(&id);
        }
        if !bedtime && !self.colonists[i].sick && (self.colonists[i].asleep || matches!(kind, Some(TaskKind::Sleep))) {
            if std::mem::take(&mut self.colonists[i].asleep) {
                let _ = w.sleep(id, None);
            }
            self.abort(i);
            self.colonists[i].status = idle();
        }
        self.run_stage(i, w, pos, now);
    }

    /// Whether colonist `i`, due to bed, first finishes the blocks it reaches from where it stands (#676). A planned
    /// sleep hour and exhaustion send it at once.
    fn finishes_group(&mut self, i: usize, w: &dyn World, pos: Vec3, now: u64) -> bool {
        let c = &self.colonists[i];
        if c.rest < super::schedule::EXHAUSTED || self.hour_kind(i, w) != super::schedule::HourKind::Anything {
            return false;
        }
        let in_reach = c.task.as_ref().is_some_and(|t| matches!(&t.kind, TaskKind::Job(k) if super::task_queue::queueable(k))
            && t.stages.front().is_some_and(|s| match &s.action {
                Action::Place { pos: block, .. } | Action::Break { pos: block, .. } | Action::SwapBlock { pos: block, .. } => within_build_range(pos, *block),
                _ => false,
            }));
        in_reach && now < *self.rt.bed_wait.entry(c.id).or_insert(now) + BED_GROUP_TICKS
    }

    /// Eats from a store it passes within reach of on its way somewhere else (#676): no detour, and only what a
    /// normal meal may be. None while the larder is short, so what there is goes to the hungry.
    pub(crate) fn eat_in_passing(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) {
        let c = &self.colonists[i];
        let id = c.id;
        // A look every few ticks: a walker covers about a block in that.
        if c.hunger >= SNACK || c.prisoner.is_some() || (now + u64::from(id.0)) % 5 != 0
            || c.task.as_ref().is_none_or(|t| t.kind == TaskKind::Eat) || !self.store_near(pos) || self.food_short_now(w) {
            return;
        }
        let Some((from, item)) = self.passing_food(i, w, pos) else { return };
        let got = if self.is_terminal(from) { self.take_network(w, id, from, &item, 1) } else { w.take(id, from, Face::Up, &item, 1) };
        let Ok(got @ 1..) = got else { return };
        let held = w.cargo(id).get(&item).copied().unwrap_or(0);
        self.ledger_took(id, from, &item, got, now, held, 0);
        let hunger = self.colonists[i].hunger;
        if self.act(i, w, &Action::Eat { item: item.clone() }, now).is_ok() {
            log::info!("foundry: {}: colonist c{} eats {item} in passing at food {hunger:.0}", self.name, id.0);
        }
    }

    /// Whether a place a meal may come from is within reach of `pos`. Positions only: no block, chest or
    /// permission is read, so a walker far from every store costs nothing.
    fn store_near(&self, pos: Vec3) -> bool {
        let staging = self.orders.iter().filter(|o| !o.done).filter_map(|o| o.staging);
        (self.rt.stockpiles.iter().chain(&self.colony_chests.known).chain(&self.rt.net.ready).copied().chain(staging))
            .any(|p| dist2(pos, p) <= REACH2)
    }

    /// The food points one `item` gives.
    fn meal_value(&self, item: &str) -> f32 {
        let food = super::food::portion(item, self.rt.rules.food_rebalance).map_or_else(|| nutrition(item).unwrap_or(0) as f32, |p| p.0);
        food * 5.0 * super::research_effects::saturation_mult(self)
    }

    /// The best plain meal in a store colonist `i` at `pos` reaches, nothing between them.
    fn passing_food(&self, i: usize, w: &dyn World, pos: Vec3) -> Option<(Pos, String)> {
        let c = &self.colonists[i];
        let read = |p| super::escape::base(w, p);
        let in_reach = |p: Pos| {
            let middle = [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.25, f64::from(p[2]) + 0.5];
            let open = |q| if q == p { super::pathing::Cell::AIR } else { read(q) };
            dist2(pos, p) <= REACH2 && !super::infest::forbids(self, c, p) && super::pathing::clear_reach(&open, pos, middle)
        };
        self.food_supply_containers(w).into_iter().filter(|&p| in_reach(p)).find_map(|p| {
            self.contents(w, p).unwrap_or_default().into_keys()
                .filter(|k| super::food::pack_rank(k) == Some(0) && super::diet::takes(self, k, c.hunger)
                    && !super::food::def(k).is_some_and(|f| f.raw && !f.raw_safe)
                    && self.available(w, p, k) > 0 && self.seed_spare(w, k) > 0 && c.hunger + self.meal_value(k) <= 100.0)
                .max_by_key(|k| nutrition(k))
                .map(|k| (p, k))
        })
    }

    /// Whether colonist `i` sleeps now. Night owls keep the other hours: asleep by day, at work by night.
    pub(crate) fn bedtime(&self, i: usize, w: &dyn World) -> bool {
        if let Some(sleep) = self.scheduled_bedtime(i, w) {
            return sleep;
        }
        // WORK_LONGER: the first hours after dusk still count as the working day.
        let dusk = w.day_time().saturating_sub(13_000);
        let night = w.is_night() && dusk >= super::research_effects::work_longer_ticks(self);
        night != traits::night_owl(&self.colonists[i].traits)
    }

    /// A hostile close by: the colonist's response (`hostility`) says whether it fights, shelters or carries on.
    fn safety(&mut self, i: usize, w: &dyn World, pos: Vec3, now: u64) {
        let c = &self.colonists[i];
        if c.asleep || matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Defend { .. }))) {
            return;
        }
        let fleeing = matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Flee));
        // A sheltering colonist stays put until the threat is well away.
        let range = (DANGER + traits::flee_extra(&c.traits)) * if fleeing { 2.0 } else { 1.0 };
        let mut near: Vec<Creature> = (self.rt.threats.iter())
            .filter(|t| !self.sparing(w, t))
            .filter(|t| {
                let d = (t.pos[0] - pos[0]).powi(2) + (t.pos[1] - pos[1]).powi(2) + (t.pos[2] - pos[2]).powi(2);
                d < range * range
            })
            .cloned()
            .collect();
        near.sort_by(|a, b| dist2(pos, block_of(a.pos)).total_cmp(&dist2(pos, block_of(b.pos))));
        let mut picked = None;
        let read = super::reach::reader(w);
        let mut probe = super::pathing::Probe::new(&read);
        for t in near {
            match self.reach_of(i, w, &mut probe, &t) {
                super::reach::Reach::Ignore => {}
                r => {
                    picked = Some((t, r));
                    break;
                }
            }
        }
        let (threat, reach) = match picked {
            Some((t, r)) => (Some(t), r),
            None => (None, super::reach::Reach::Ignore),
        };
        let c = &self.colonists[i];
        let react = threat.as_ref().map_or(React::CarryOn, |t| {
            let cornered = dist2(pos, block_of(t.pos)) < 2.5 * 2.5;
            let insect = !c.guards() && !c.drafted && super::infest::hive_insect(self, t);
            let response = if insect { Response::Flee } else { self.response_of(c) };
            let react = hostility::react(response, cornered, c.is_child(now), self.rt.downed.contains(&c.id));
            if react == React::Fight && (c.incapable_of_violence() || reach == super::reach::Reach::Cover || super::hand_use::check_equip(&c.body, Slot::MainHand, Some("weapon"), super::hand_use::threshold(&self.rt.rules)).is_err()) { React::Flee } else { react }
        });
        match threat {
            Some(threat) if react == React::Fight => self.engage(i, &threat, now),
            Some(threat) if react == React::Flee => {
                if !fleeing {
                    self.abort(i);
                    let open = self.shelters(i).filter(|&p| !super::infest::keeps_out(self, &self.colonists[i], p));
                    let safe = hostility::refuge(open, pos, threat.pos).unwrap_or_else(|| self.safe_spot(&threat, pos));
                    self.colonists[i].task = Some(Task::new(TaskKind::Flee, vec![Stage::new(safe, Action::Watch)], vec![], now));
                    self.colonists[i].status = line!("status.foundry_settlements.fleeing", "Fleeing the %s", super::Arg::entity(&threat.kind));
                }
            }
            _ if fleeing => {
                self.abort(i);
                self.colonists[i].status = idle();
            }
            _ => {}
        }
    }

    /// Sends colonist `i` at `threat`, ready to strike on arrival; a held claim stays with its holder.
    pub(crate) fn engage(&mut self, i: usize, threat: &Creature, now: u64) {
        if super::hand_use::check_equip(&self.colonists[i].body, Slot::MainHand, Some("weapon"), super::hand_use::threshold(&self.rt.rules)).is_err() {
            return;
        }
        let key = JobKey::Defend { target: threat.handle };
        self.abort(i);
        self.rt.claims.entry(key.clone()).or_insert(self.colonists[i].id);
        let mut task = Task::new(TaskKind::Job(key), vec![Stage::new(block_of(threat.pos), Action::Attack { target: threat.handle })], vec![], now);
        task.worked = HIT_EVERY * 100;
        self.colonists[i].task = Some(task);
        self.colonists[i].status = line!("status.foundry_settlements.fighting", "Fighting the %s", super::Arg::entity(&threat.kind));
    }

    /// Somewhere away from a threat: ten blocks straight away from it, kept inside the camp, and
    /// toward the centre when the camp's edge is behind.
    fn safe_spot(&self, threat: &Creature, pos: Vec3) -> Pos {
        let (mut dx, mut dz) = (pos[0] - threat.pos[0], pos[2] - threat.pos[2]);
        let len = (dx * dx + dz * dz).sqrt();
        if len < 0.1 {
            (dx, dz) = ((self.center[0] as f64 - threat.pos[0]).signum(), 1.0);
        } else {
            (dx, dz) = (dx / len, dz / len);
        }
        let r = (self.radius - 2).max(4) as f64;
        let mut x = pos[0] + dx * 10.0;
        let mut z = pos[2] + dz * 10.0;
        let (cx, cz) = (self.center[0] as f64 + 0.5, self.center[2] as f64 + 0.5);
        let (ox, oz) = (x - cx, z - cz);
        let out = (ox * ox + oz * oz).sqrt();
        if out > r {
            x = cx + ox / out * r;
            z = cz + oz / out * r;
        }
        [x.floor() as i32, pos[1].floor() as i32, z.floor() as i32]
    }

    /// Walks toward the current stage or works it.
    pub(crate) fn run_stage(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) {
        let id = self.colonists[i].id;
        let recovery_requested = w.take_stuck_recovery_request(id);
        // A downed raider the prison wants alive is no longer hit (RC1).
        let spare = match self.colonists[i].task.as_ref().and_then(|t| t.stages.front()).map(|st| &st.action) {
            Some(Action::Attack { target }) => self.rt.threats.iter().find(|c| c.handle == *target).is_some_and(|c| self.sparing(&*w, c)),
            _ => false,
        };
        if spare {
            self.finish(i, now);
            return;
        }
        // FIRE-F4: out before it got there; and a burning colonist moves.
        if self.fight_stale(i) {
            self.abort(i);
            self.colonists[i].status = idle();
            return;
        }
        if let Some(Action::BeatOut { who }) = self.colonists[i].task.as_ref().and_then(|t| t.stages.front()).map(|st| &st.action) {
            if let Some(at) = w.colonist_pos(ColonistId(*who)) {
                if let Some(stage) = self.colonists[i].task.as_mut().and_then(|t| t.stages.front_mut()) {
                    stage.at = block_of(at);
                }
            }
        }
        // Creatures move: chase targets to where they are now.
        if let Some(task) = self.colonists[i].task.as_mut() {
            if let Some(stage) = task.stages.front_mut() {
                let target = match &stage.action {
                    Action::Attack { target } | Action::Interact { target, .. } => Some(*target),
                    other => super::animals::action_target(other).or_else(|| super::mobs::action_target(other)),
                };
                if let Some(t) = target {
                    let found = (self.rt.threats.iter())
                        .chain(self.rt.pvp.foes.iter())
                        .chain(self.rt.animals.iter().map(|(_, a)| a))
                        .chain(self.rt.wild.iter())
                        .chain(self.rt.downed_animals.iter())
                        .chain(self.rt.dead_animals.iter())
                        .chain(self.rt.tamed_animals.iter())
                        .find(|c| c.handle == t);
                    let hunt = matches!(stage.action, Action::Attack { .. }) && matches!(task.kind, TaskKind::Job(JobKey::Hunt { .. }));
                    if hunt && (self.raid_ai.fates.hunt_kills.get(&id) == Some(&t) || self.rt.dead_animals.iter().any(|c| c.handle == t)) {
                        self.finish(i, now);
                        return;
                    }
                    match found {
                        Some(c) => stage.at = block_of(c.pos),
                        None if matches!(stage.action, Action::Attack { .. }) => {
                            // Gone (dead or fled): the fight is over.
                            let won = self.rt.claims.iter().any(|(k, c)| *c == id && matches!(k, JobKey::Defend { target } if *target == t));
                            if won && !self.colonist_away_on_pvp(i) {
                                self.colonists[i].memory.record(now, EventKind::Defended { against: "monster".into() });
                            }
                            self.finish(i, now);
                            return;
                        }
                        None => {}
                    }
                }
            }
        }
        if let Some(Action::Attack { target }) = self.colonists[i].task.as_ref().and_then(|t| t.stages.front()).map(|st| &st.action) {
            if self.shoot_stage(i, w, pos, *target, now) {
                self.lower_shield(i, w);
                return;
            }
        }
        self.cancel_draw(self.colonists[i].uuid);
        let asleep = self.colonists[i].asleep;
        // The lowest a builder works from: its order's dug floor. Below that it is in a pit or under
        // the site, and walks (or is moved) out first.
        let floor = match self.colonists[i].task.as_ref().map(|t| &t.kind) {
            Some(TaskKind::Job(JobKey::Place { order, .. } | JobKey::Clear { order, .. } | JobKey::Fill { order, .. })) => self.orders.iter().find(|o| o.id == *order).map_or(i32::MAX, |o| o.origin[1] - 2),
            _ => i32::MAX,
        };
        if let Some(TaskKind::Job(JobKey::BlockOrder { order })) = self.colonists[i].task.as_ref().map(|t| &t.kind) {
            if let Err(reason) = self.block_order_open(*order, &*w) {
                self.drop_block_order(i, w, reason, now);
                return;
            }
        }
        if super::animals::leading::before_stage(self, i, w, pos, now) {
            return;
        }
        let edge = match self.colonists[i].task.as_ref().and_then(|t| t.stages.front()).map(|s| &s.action) {
            Some(Action::PickUp { handle }) => self.edge_reach(i, &*w, *handle).is_some(),
            _ => false,
        };
        let cooking = matches!(self.colonists[i].task.as_ref().and_then(|t| t.stages.front()).map(|s| &s.action), Some(Action::MachineRun { run }) if self.campfire_run(*run));
        let Some(task) = self.colonists[i].task.as_mut() else { return };
        let Some(mut stage) = task.stages.front().cloned() else {
            self.finish(i, now);
            return;
        };
        // Already in bed: never re-path or fail with NoPath if lying offset on the other half of the bed.
        if asleep {
            task.since = now;
            task.best = f64::INFINITY;
            task.repathed = false;
            task.step_asides = 0;
            task.stood = 0;
            w.stop(id);
            if let Action::Sleep { bed } = stage.action {
                if let Err(reason) = w.sleep(id, Some(bed)) {
                    self.colonists[i].asleep = false;
                    self.fail(i, reason, now);
                }
            }
            return;
        }
        // The loose entity may be off-centre or have fallen since planning. Never chase
        // it into a different cell without checking that route on the next pass.
        let (pickup, pickup_at) = match (&task.kind, &stage.action) {
            (TaskKind::Job(key @ (JobKey::Collect { .. } | JobKey::Place { .. } | JobKey::Fill { .. } | JobKey::Deliver { .. })), Action::PickUp { handle }) if self.rt.rules.task_queue => {
                let at = w.loose_position(*handle, stage.at);
                let read = |p| super::escape::base(w, p);
                if at.is_none_or(|p| !super::pathing::pickup_still_in_range(&read, stage.at, p)) {
                    let key = key.clone();
                    self.abort(i);
                    if matches!(key, JobKey::Collect { .. }) { let gone = JobKey::Collect { handle: *handle }; self.rt.board.retain(|j| j.key != gone); }
                    self.rt.replan = true;
                    w.stop(id);
                    return;
                }
                (at.map(|p| edge || (0..3).map(|k| (p[k] - pos[k]).powi(2)).sum::<f64>() <= 9.0), at)
            }
            _ => (None, None),
        };
        let d2 = dist2(pos, stage.at);
        let close = match stage.action {
            // FIRE-F4: a fighter goes to its spot, not just within reach of it (which may be in the fire).
            // From the foot of its own bed too: a slab over the head leaves no room to stand there.
            Action::Sleep { .. } => BED2,
            // Deep enough in that the animal behind gets through the gate.
            Action::Unleash { .. } => super::animals::leading::LET_GO_REACH2,
            Action::Hold | Action::Watch | Action::Recreate { .. } | Action::Beat { .. } | Action::Splash { .. } => 2.0,
            Action::Attack { .. } | Action::Interact { .. } | Action::BeatOut { .. } | Action::Trade { .. } => MELEE2,
            // #706: close enough that the food popping off a campfire is within pick-up reach.
            Action::MachineRun { .. } if cooking => 1.5 * 1.5,
            _ if super::animals::action_target(&stage.action).is_some() || super::mobs::action_target(&stage.action).is_some() => MELEE2,
            _ => REACH2,
        };
        let fleeing = matches!(task.kind, TaskKind::Flee);
        // Building work is done from where the builder is, when that is near enough.
        let up = block_of(pos)[1] >= floor;
        let (reached, in_way) = match (&task.kind, &stage.action) {
            (TaskKind::Job(JobKey::Place { .. } | JobKey::Fill { .. }), Action::Place { pos: block, .. }) => (up && within_build_range(pos, *block), in_cell(pos, *block)),
            (TaskKind::Job(JobKey::Place { .. }), Action::Turn { pos: block }) => (up && within_build_range(pos, *block), false),
            // Not the floor under its own feet.
            (TaskKind::Job(JobKey::Clear { .. }), Action::Break { pos: block, .. }) => {
                let under = if self.rt.rules.task_queue { supports_worker(w, pos, *block) } else { stands_on(pos, *block) };
                let safe = up && !under;
                (safe && within_build_range(pos, *block), self.rt.rules.task_queue && !safe)
            }
            (_, Action::PickUp { .. }) if pickup.is_some() => (pickup == Some(true), pickup == Some(false)),
            _ => (false, false),
        };
        if in_way || (d2 > close && !reached) {
            let closer = d2 + 0.25 < task.best;
            if closer {
                task.best = d2;
            }
            // Along its own path the walker says when it gained ground: the way down a stair may lead off first.
            let gained = match w.walk_progress(id) {
                Some(at) => (at > task.since).then_some(at),
                None => closer.then_some(now),
            };
            if let Some(at) = gained {
                task.since = at;
                task.repathed = false;
            }
            // A walker may report ground gained while its colonist jitters in place: the cells it walks tell.
            if now > task.walked_at + 10 {
                task.trod.clear();
                task.trod_at = now;
            }
            task.walked_at = now;
            let cell = block_of(pos);
            let new_cell = !task.trod.contains(&cell);
            if new_cell {
                if task.trod.len() == TROD_CELLS {
                    task.trod.remove(0);
                }
                task.trod.push(cell);
            }
            if new_cell || closer {
                task.trod_at = now;
                task.rewalked = false;
            }
            let (since, asides) = (task.since, task.step_asides);
            // In reach, and only its own body or footing is in the way (#680): it takes a quicker way out at once,
            // and waits little when it does not move. One walking off the block is left to walk.
            let own = in_way && up && match &stage.action {
                Action::Place { pos: block, .. } | Action::Break { pos: block, .. } | Action::SwapBlock { pos: block, .. } => within_build_range(pos, *block),
                _ => false,
            };
            let left = if own { exit_walk(&*w, pos, stage.at, &stage.action, 0.0).unwrap_or(f64::MAX) } else { 0.0 };
            if own && closer {
                task.since = now;
            }
            // Its own movement tells: near its spot, neither the walker nor the distance shows a small step.
            if !in_way {
                task.stood = 0;
            } else if (0..3).any(|k| (pos[k] - task.stood_at[k]).abs() > 0.05) {
                task.stood_at = pos;
                task.stood = 0;
            } else {
                task.stood = task.stood.saturating_add(1);
            }
            let stalled = if own { task.stood >= STILL_ASIDE[usize::from(asides.min(1))] } else { gained.is_none() && now >= since + 8 };
            if self.rt.rules.task_queue && in_way && asides < 2 && (stalled || (own && asides == 0 && left > QUICK_EXIT)) {
                let step = self.step_aside_for_in_way(i, &*w, pos, stage.at, &stage.action, floor, pickup_at)
                    .filter(|&s| stalled || exit_walk(&*w, pos, s, &stage.action, ARRIVES).is_some_and(|d| d < left));
                if let Some(step) = step {
                    let task = self.colonists[i].task.as_mut().expect("task checked above");
                    task.stages.front_mut().expect("stage checked above").at = step;
                    stage.at = step;
                    task.step_asides += 1;
                    task.stood = 0;
                    task.since = now;
                    task.best = f64::INFINITY;
                    task.repathed = false;
                    task.trod_at = now;
                    // The walker keeps its old path to a goal this near for a second otherwise (#680).
                    w.repath(id);
                }
            }
            let task = self.colonists[i].task.as_mut().expect("task checked above");
            // No spot got it clear: another colonist or a later try does better than standing until the timeout.
            let short = in_way && matches!(stage.action, Action::PickUp { .. }) && block_of(pos) == stage.at;
            if self.rt.rules.task_queue && (own || short) && task.stood >= STILL_GIVE_UP {
                self.give_up_stage(i, w, pos, stage.at, now);
                return;
            }
            let timed_out = gained.is_none() && now > task.since + STUCK_TICKS || now > task.trod_at + STUCK_TICKS;
            if let Action::Attack { target } = stage.action {
                if gained.is_none() && now > task.since + super::reach::GIVE_UP_TICKS {
                    let at = [f64::from(stage.at[0]) + 0.5, f64::from(stage.at[1]), f64::from(stage.at[2]) + 0.5];
                    self.give_up_chase(i, w, target, at, now);
                    return;
                }
            }
            if (timed_out || recovery_requested) && !matches!(stage.action, Action::Attack { .. }) {
                // MineColonies' stuck handler: a citizen that cannot walk out is moved to its work.
                let kind = task.kind.clone();
                let tried = task.rescued;
                if !tried && !matches!(kind, TaskKind::Flee | TaskKind::Order | TaskKind::Draft | TaskKind::Loiter)
                    && pickup.is_none() {
                    // The end of its own path first (the last place known walkable), else a free spot by the work.
                    let end = w.path_end(id).filter(|end| !in_way && block_of(*end) != block_of(pos) && dist2(*end, stage.at) <= close);
                    let spot = end.or_else(|| self.freeing_spot(w, pos, stage.at, close).map(|p| [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5]));
                    if let Some(spot) = spot {
                        if self.rt.stuck_logged.insert((id, stage.at)) {
                            log::warn!("foundry: {}: colonist c{} stuck at {:?} on the way to {:?}, moved to {:?}", self.name, id.0, block_of(pos), stage.at, block_of(spot));
                        }
                        let task = self.colonists[i].task.as_mut().expect("task checked above");
                        task.rescued = true;
                        task.best = f64::INFINITY;
                        task.since = now;
                        task.trod_at = now;
                        w.stop(id);
                        w.place_colonist(id, spot);
                        if let Some(ai) = &mut self.ai { ai.rescue(id); }
                        return;
                    }
                }
                if timed_out && kind == TaskKind::Loiter {
                    // A rest spot it cannot reach is no failure: the escape logic or the next pass deals with it.
                    self.abort(i);
                    w.stop(id);
                    return;
                }
                if timed_out {
                    self.colonists[i].task.as_mut().expect("task checked above").rescued = true;
                    let mut reason = Reason::NoPath;
                    if stage.action.at_bench() && self.colonists[i].task.as_ref().is_some_and(|t| t.bench.is_some()) {
                        if self.try_other_side(i, &*w, stage.at, now) {
                            return;
                        }
                        reason = Reason::NoBenchRoom;
                    }
                    self.note_no_way(i, pos, stage.at, now, false);
                    self.fail(i, reason, now);
                    w.stop(id);
                    return;
                }
            }
            let task = self.colonists[i].task.as_mut().expect("task checked above");
            if gained.is_none() && now > task.since + STUCK_TICKS / 2 && !task.repathed {
                task.repathed = true;
                w.repath(id);
            }
            if now > task.trod_at + STUCK_TICKS / 2 && !task.rewalked {
                task.rewalked = true;
                w.repath(id);
            }
            let task = self.colonists[i].task.as_ref().expect("task checked above");
            let urgent = fleeing || task.kind == TaskKind::Draft || matches!(stage.action, Action::Attack { .. }) || matches!(&task.kind, TaskKind::Job(k) if super::fire_fighting::is_fire_work(k));
            let pace = traits::move_mult(&self.colonists[i].traits) * f64::from(super::research_effects::walk_mult(self));
            let load = if self.rt.carrying.iter().any(|(_, c)| *c == id) || self.rt.carried_animal.values().any(|&c| c == id) { 0.8 } else { 1.0 };
            if urgent && self.colonists[i].body.can_sprint() {
                w.sprint_to(id, stage.at, RUN * pace * load);
            } else {
                // Getting off the block it is to work is a quick hop, not a stroll.
                w.walk_to(id, stage.at, if own { RUN } else { SPEED } * pace * load);
            }
            if !urgent {
                let reserved: std::collections::HashSet<u64> = self.rt.claims.keys().filter_map(|key| match key { JobKey::Collect { handle } => Some(*handle), _ => None })
                    .chain(self.colonists.iter().filter_map(|colonist| colonist.task.as_ref()).flat_map(|task| task.stages.iter()).filter_map(|stage| match &stage.action { Action::PickUp { handle } => Some(*handle), _ => None })).collect();
                super::loose_items::collect_on_route(w, id, pos, self.center, &reserved);
                self.eat_in_passing(i, w, pos, now);
            }
            return;
        }
        // Being there is progress: one pushed or woken off its spot later is walked back, not failed.
        task.since = now;
        task.best = f64::INFINITY;
        task.repathed = false;
        task.step_asides = 0;
        if matches!(stage.action, Action::Hold | Action::Watch) && matches!(task.kind, TaskKind::Order | TaskKind::Flee | TaskKind::Post | TaskKind::Draft) {
            w.stop(id);
            return;
        }
        if (stage.action.at_bench() && task.bench.is_some()) || task.kind == TaskKind::Loiter {
            // Held at the work cell: a stopped villager brain strolls off during long work.
            w.walk_to(id, stage.at, SPEED);
        } else if !matches!(stage.action, Action::Attack { .. }) {
            w.stop(id);
        }
        if let Action::Attack { target } = stage.action {
            self.guard_tick(i, w, pos, now);
            if self.colonists[i].task.as_ref().is_some_and(|t| t.worked == 0) {
                self.rt.hopped.remove(&id);
            }
            let hopped = self.rt.hopped.contains(&id);
            let speed = self.stage_speed(i, w, &stage, now);
            let due = self.colonists[i].task.as_ref().is_some_and(|t| super::shield::hop_due(t.worked, w.melee_attack_pace(id) as u32, speed));
            let target_at = self.rt.threats.iter().find(|t| t.handle == target).map(|t| t.pos);
            if let Some(at) = target_at.filter(|_| due && !hopped) {
                if self.crit_hop(i, w, pos, at) {
                    self.rt.hopped.insert(id);
                }
            }
        }
        // Leave an occupied block for its occupant before spending a full dig on it.
        let starting = self.colonists[i].task.as_ref().is_some_and(|t| t.worked == 0 && t.dug == 0.);
        if starting && self.release_occupied_clear(i, w, &stage.action, now) { return; }
        // Work there for the stage's time, faster with skill, mood and traits.
        let mut dwell = match stage.action {
            Action::Attack { .. } => w.melee_attack_pace(id) as u32,
            _ => stage.dwell,
        };
        let vanilla = match self.colonists[i].task.as_ref().and_then(|t| t.dig_rate) {
            Some(rate) => rate,
            None => {
                let rate = self.vanilla_dig_progress(i, w, &stage);
                if let Some(task) = self.colonists[i].task.as_mut() {
                    task.dig_rate = Some(rate);
                }
                rate
            }
        };
        if let Some(rate) = vanilla {
            if !(rate.is_finite() && rate > 0.0) {
                self.fail(i, Reason::Refused(String::from("cannot be broken")), now);
                return;
            }
            dwell = 1;
        }
        if dwell > 0 {
            // FIRE-F4: a blow takes the same time whatever the skill (the colony sim's firefighting has none).
            let speed = self.stage_speed(i, w, &stage, now);
            let task = self.colonists[i].task.as_mut().expect("task checked above");
            if let Some(rate) = vanilla {
                task.dug += rate * speed;
                if task.dug < 1.0 {
                    return;
                }
            } else if task.worked < dwell * 100 {
                task.worked += (speed * 100.0) as u32;
                // A block's last tick of work also sets it: no tick between the work and the block.
                let build = matches!(task.kind, TaskKind::Job(ref k) if super::task_queue::queueable(k));
                if !(build && task.worked >= dwell * 100) {
                    return;
                }
            }
        }
        // Someone may have stepped onto the block after the first dig tick.
        if !starting && self.release_occupied_clear(i, w, &stage.action, now) { return; }
        // Surplus returns share a builder's supply trip. The player can change
        // storage permissions or the stockpile filter while the worker walks.
        if let Action::Put { to, item, .. } = &stage.action {
            let returning = matches!(self.colonists[i].task.as_ref().map(|t| &t.kind),
                Some(TaskKind::Job(JobKey::Place { .. } | JobKey::Fill { .. })));
            if returning && !self.is_terminal(*to) && (!self.rt.stockpiles.contains(to) || !self.accepts(*to, item)
                || ((stage.colony_chest || w.is_colony_storage(*to)) && !self.may_use_colony_chest(w, *to))) {
                self.rt.replan = true;
                self.abort(i);
                w.stop(id);
                return;
            }
            let storing = matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Deposit));
            if storing && w.is_colony_storage(*to) && !self.may_use_colony_chest(w, *to) {
                self.rt.replan = true;
                self.abort(i);
                w.stop(id);
                return;
            }
        }
        if let Action::Take { from, face, .. } = &stage.action {
            let food_take = match self.colonists[i].task.as_ref().map(|t| &t.kind) {
                Some(TaskKind::Eat) => true,
                Some(TaskKind::Job(JobKey::FeedPatient { .. }) | TaskKind::Recreate { .. }) => *face == Face::Up,
                _ => false,
            };
            if food_take && !self.rt.net.ready.contains(from) && !self.food_supply_containers(w).contains(from) {
                self.rt.replan = true;
                self.fail(i, Reason::Refused(String::from("storage unavailable")), now);
                return;
            }
        }
        let mut barred = false;
        if stage.colony_chest {
            if let Action::Take { from, .. } | Action::TakeWorn { from, .. } | Action::TakeSturdiest { from, .. } = &stage.action {
                barred = !self.may_use_colony_chest(w, *from);
                if barred && !stage.optional {
                    self.rt.replan = true;
                    self.fail(i, Reason::Refused(String::from("storage unavailable")), now);
                    return;
                }
            }
        }
        let done = if barred { Ok(true) } else { self.act(i, w, &stage.action, now) };
        match done.or_else(|reason| if stage.optional { Ok(true) } else { Err(reason) }) {
            Ok(true) => {
                let Some(task) = self.colonists[i].task.as_mut() else { return };
                if matches!(stage.action, Action::Sleep { .. }) {
                    self.colonists[i].asleep = true;
                    self.colonists[i].status = line!("status.foundry_settlements.sleeping", "Sleeping");
                    return;
                }
                let carry = if matches!(task.kind, TaskKind::Job(ref k) if super::task_queue::queueable(k)) { task.worked.saturating_sub(stage.dwell * 100) } else { 0 };
                let block = match &task.kind {
                    TaskKind::Job(k) => super::task_queue::order_of(k),
                    _ => None,
                };
                task.stages.pop_front();
                task.last_at = Some(stage.at);
                task.best = f64::INFINITY;
                task.since = now;
                task.worked = 0;
                task.dig_rate = None;
                task.dug = 0.0;
                task.rescued = false;
                task.repathed = false;
                task.step_asides = 0;
                task.stood = 0;
                if task.stages.is_empty() {
                    self.finish(i, now);
                    if let Some(order) = block {
                        if let Some(ai) = &mut self.ai { ai.block_done(id, now); }
                        self.queue_block_done(i, order, &*w);
                    }
                    // A due errand goes first; else the next block starts now with this one's surplus work.
                    if (block.is_some() || !self.colonists[i].queue.is_empty()) && w.cargo_overflow(id).is_empty()
                        && !self.start_errand(i, &*w, now) && self.queue_next(i, &*w, now)
                    {
                        if let Some(next) = self.colonists[i].task.as_mut() {
                            next.worked = carry;
                        }
                        self.queue_fill(i, &*w);
                    }
                } else if self.fight_after_stage(i) {
                    // FIRE-F4: priorities 3 and 4 finish their stage, then go.
                    self.abort(i);
                    self.rt.dispatch_now = true;
                }
            }
            Ok(false) => {
                // Not done yet (another hit): start the next round of work.
                if let Some(task) = self.colonists[i].task.as_mut() {
                    task.worked = 0;
                    task.dig_rate = None;
                    task.dug = 0.0;
                    task.since = now;
                }
            }
            Err(reason) => self.fail(i, reason, now),
        }
    }

    /// Whether another colonist stands on the block a Clear job would dig: it would be dug for nothing.
    pub(crate) fn clear_occupied_elsewhere(&self, i: usize, w: &dyn World, job: &Job) -> bool {
        if !self.rt.rules.task_queue || !matches!(job.key, JobKey::Clear { .. }) {
            return false;
        }
        let id = self.colonists[i].id;
        self.colonists.iter().any(|c| c.id != id && w.colonist_pos(c.id).is_some_and(|p| supports_worker(w, p, job.at)))
    }

    fn release_occupied_clear(&mut self, i: usize, w: &dyn World, action: &Action, now: u64) -> bool {
        if !self.rt.rules.task_queue { return false; }
        let Action::Break { pos, .. } = action else { return false };
        let Some(TaskKind::Job(key @ JobKey::Clear { .. })) = self.colonists[i].task.as_ref().map(|t| &t.kind) else { return false };
        let id = self.colonists[i].id;
        if !self.colonists.iter().any(|c| c.id != id && w.colonist_pos(c.id).is_some_and(|p| supports_worker(w, p, *pos))) {
            return false;
        }
        self.rt.retry_after.entry(id).or_default().insert(key.clone(), now + DISPATCH_EVERY);
        self.note_bypass(i, super::task_queue::Bypass::Occupied);
        self.abort(i);
        self.rt.dispatch_now = true;
        true
    }

    /// A nearby cell a queued worker blocking its own work can step to: it keeps the work in reach and never overlaps the block.
    #[allow(clippy::too_many_arguments)]
    fn step_aside_for_in_way(&self, i: usize, w: &dyn World, pos: Vec3, stage_at: Pos, action: &Action, floor: i32, pickup_at: Option<Vec3>) -> Option<Pos> {
        let here = block_of(pos);
        let center = |p: Pos| [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5];
        let usable = |p: Pos| p != here && p != stage_at && standable(w, p) && !self.burning_cell(p);
        let mut best: Option<((bool, i32, u32), Pos)> = None;
        let mut offer = |score: (bool, i32, u32), p: Pos| {
            if best.is_none_or(|(s, _)| score < s) {
                best = Some((score, p));
            }
        };
        match action {
            Action::Break { pos: block, .. } | Action::Place { pos: block, .. } | Action::SwapBlock { pos: block, .. } => {
                let breaking = matches!(action, Action::Break { .. });
                for dy in [0, 1, -1] {
                    for dx in -3i32..=3 {
                        for dz in -3i32..=3 {
                            let p = [here[0] + dx, here[1] + dy, here[2] + dz];
                            if p[1] < floor || !usable(p) || !within_build_range(center(p), *block) {
                                continue;
                            }
                            let clear = if breaking { !supports_worker(w, center(p), *block) } else { !in_cell(center(p), *block) };
                            if !clear {
                                continue;
                            }
                            let level = if breaking { block[1] + 1 } else { block[1] };
                            let beside = p[1] == level && (p[0] - block[0]).abs() <= 1 && (p[2] - block[2]).abs() <= 1;
                            // Of the cells on one level, the one it is out of the way toward soonest.
                            let exit = exit_walk(w, pos, p, action, ARRIVES).map_or(999, |d| (d * 100.0) as i32);
                            offer((beside, (p[1] - here[1]).abs() * 1000 + exit, manhattan(p, here)), p);
                        }
                    }
                }
            }
            Action::PickUp { .. } => {
                let loose = pickup_at?;
                let read = |p| super::escape::base(w, p);
                let cur_d2 = (0..3).map(|k| (loose[k] - pos[k]).powi(2)).sum::<f64>();
                let ability = w.traversal(self.colonists[i].id);
                for dy in [0, -1, 1] {
                    for dx in -2i32..=2 {
                        for dz in -2i32..=2 {
                            let p = [here[0] + dx, here[1] + dy, here[2] + dz];
                            if !usable(p) || !super::pathing::pickup_still_in_range(&read, p, loose) {
                                continue;
                            }
                            let p_d2 = (0..3).map(|k| (loose[k] - center(p)[k]).powi(2)).sum::<f64>();
                            // Strictly closer, and the way back must exist so the step never leads into a one-way drop.
                            if p_d2 + 0.05 >= cur_d2 || !super::pathing::find_with_traversal(&read, center(p), here, ability).is_some_and(|path| path.complete) {
                                continue;
                            }
                            offer((p_d2 > 4.41, (p_d2 * 1000.0) as i32, manhattan(p, here)), p);
                        }
                    }
                }
            }
            _ => return None,
        }
        best.map(|(_, p)| p)
    }

    /// Keeps and logs what colonist `i` was doing when no way led to its spot; a give-up is logged every time.
    fn note_no_way(&mut self, i: usize, pos: Vec3, at: Pos, now: u64, gave_up: bool) {
        let id = self.colonists[i].id;
        let Some(task) = self.colonists[i].task.as_ref() else { return };
        let what = format!("for {:?}, step asides {}", task.kind, task.step_asides);
        let note = format!("t={now} c{} no path to {at:?} {what} from {:?}", id.0, block_of(pos));
        if self.rt.fails.len() >= 12 {
            self.rt.fails.remove(0);
        }
        self.rt.fails.push(note);
        if gave_up {
            log::warn!("foundry: {}: colonist c{} stood still and gave up {at:?} from {:?} {what}", self.name, id.0, block_of(pos));
        } else if self.rt.stuck_logged.insert((id, at)) {
            log::warn!("foundry: {}: colonist c{} found no way to {at:?} from {:?} {what}", self.name, id.0, block_of(pos));
        }
    }

    /// Ends a stage whose colonist stays in its own way or short of its item.
    fn give_up_stage(&mut self, i: usize, w: &mut dyn World, pos: Vec3, at: Pos, now: u64) {
        let id = self.colonists[i].id;
        self.note_no_way(i, pos, at, now, true);
        self.count_stall(i, w, now);
        self.fail(i, Reason::NoPath, now);
        w.stop(id);
    }

    /// The middle of its cell, when colonist `i` may take the item from there (#668): the step-asides failed, the
    /// item is out of reach only because it stands at the cell's edge, nothing is between, and it is nobody else's.
    fn edge_reach(&self, i: usize, w: &dyn World, handle: u64) -> Option<Vec3> {
        let id = self.colonists[i].id;
        let task = self.colonists[i].task.as_ref()?;
        let at = task.stages.front()?.at;
        let pos = w.colonist_pos(id)?;
        if block_of(pos) != at || task.stood < STILL_GIVE_UP / 2 {
            return None;
        }
        let loose = w.loose_position(handle, at)?;
        let middle = [f64::from(at[0]) + 0.5, pos[1], f64::from(at[2]) + 0.5];
        let far = |from: Vec3| (0..3).map(|k| (loose[k] - from[k]).powi(2)).sum::<f64>() > 9.0;
        let takes = |s: &Stage| matches!(s.action, Action::PickUp { handle: h } if h == handle);
        let theirs = self.rt.claims.get(&JobKey::Collect { handle }).is_some_and(|c| *c != id)
            || self.colonists.iter().any(|c| c.id != id && c.task.as_ref().is_some_and(|t| t.stages.iter().any(takes)));
        let read = |p| super::escape::base(w, p);
        (far(pos) && !far(middle) && !theirs && super::pathing::clear_reach(&read, pos, loose)).then_some(middle)
    }

    /// A spot by `at` for a stuck colonist two or more levels off it or on a building site, else `None`.
    fn freeing_spot(&self, w: &dyn World, pos: Vec3, at: Pos, close: f64) -> Option<Pos> {
        let here = block_of(pos);
        let on_site = self.orders.iter().filter(|o| !o.done).any(|o| {
            let (min, max) = o.bounds();
            (min[0]..=max[0]).contains(&here[0]) && (min[2]..=max[2]).contains(&here[2]) && (min[1] - 4..=max[1]).contains(&here[1])
        });
        if (at[1] - here[1]).abs() < 2 && !on_site {
            return None;
        }
        let mut best: Option<((i32, u32), Pos)> = None;
        for dy in -1..=2 {
            for dx in -3i32..=3 {
                for dz in -3i32..=3 {
                    let p = [at[0] + dx, at[1] + dy, at[2] + dz];
                    if p != here && dist2([p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5], at) <= close && standable(w, p) && !self.burning_cell(p) {
                        let level = if here[1] - at[1] >= 2 { dy.abs() } else { -p[1] };
                        let score = (level, manhattan(p, at));
                        if best.is_none_or(|(s, _)| score < s) {
                            best = Some((score, p));
                        }
                    }
                }
            }
        }
        best.map(|(_, p)| p)
    }

    /// Work done per base tick on `stage`, as a multiplier (skill, mood, body, light, poison).
    pub(crate) fn stage_speed(&self, i: usize, w: &dyn World, stage: &Stage, now: u64) -> f32 {
        let work = match self.colonists[i].task.as_ref().map(|t| &t.kind) {
            Some(TaskKind::Job(k)) => Some(k.work()),
            _ => None,
        };
        let light_mult = w.colonist_pos(self.colonists[i].id).and_then(|p| self.effective_light_level(w, block_of(p))).map_or(1.0, super::lights::work_speed_factor);
        let fighting = matches!(stage.action, Action::Attack { .. });
        let drive = if fighting { 1.0 } else { self.colonists[i].frenzy(super::inspirations::Kind::WorkFrenzy, now) * self.colonists[i].tonics.effects(now).work };
        match stage.action {
            Action::Beat { .. } | Action::BeatOut { .. } | Action::Splash { .. } => self.fight_speed(i) * drive,
            _ => work.map_or(1.0, |wk| {
                self.colonists[i].speed(wk)
                    * self.colonists[i].capacities().work_speed(super::body::work_class(wk))
                    * self.poison_work(i, now)
                    * light_mult
                    * self.workshop_power_bonus(stage.at, wk)
                    * super::colonist_requests::direction::work_speed(self, wk)
                    * drive
            }),
        }
    }

    /// Does a stage's action. `Ok(true)` when the stage is done, `Ok(false)` to work it again.
    fn act(&mut self, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
        let id = self.colonists[i].id;
        match action {
            Action::Trade { trader, item, count, buy } => {
                let mut jobs = Vec::new();
                self.plan_colonist_trade(w, &mut jobs);
                let valid = jobs.iter().any(|j| matches!(&j.detail, Detail::Trade { trader: t, item: x, count: n, buy: b } if t == trader && x == item && n == count && b == buy));
                let close = w.colonist_pos(id).zip(w.guest_pos(*trader)).is_some_and(|(a, b)| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>() <= 9.0);
                if close && ((valid && self.colonist_exchange(w, *trader, item, *count, *buy, now)) || self.village_exchange(w, *trader, item, *count, *buy)) {
                    self.colonists[i].title_progress.record("trades_made", 1, now / 24_000);
                    Ok(true)
                } else { Err(Reason::NoStation) }
            }
            Action::Take { from, face, item, count, plain } => {
                let got = if self.is_terminal(*from) {
                    self.take_network(w, id, *from, item, *count)?
                } else if *plain {
                    w.take_plain(id, *from, *face, item, *count)?
                } else {
                    w.take(id, *from, *face, item, *count)?
                };
                self.settle(i, *from, item, *count);
                if got == 0 {
                    return Err(Reason::WaitingFor(item.clone()));
                }
                let bad = self.cook_batch_bad(i, *from, item, got);
                if matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::CookUnload { .. }))) && super::perish::is_food(item) {
                    self.colonists[i].title_progress.record("meals_cooked", u64::from(got.saturating_sub(bad)), now / 24_000);
                }
                let held = w.cargo(id).get(item).copied().unwrap_or(0);
                self.ledger_took(id, *from, item, got, now, held, bad);
                self.note_collected(i, w, *from, item);
                Ok(true)
            }
            Action::TakeSturdiest { from, item, count } => {
                let got = if self.is_terminal(*from) { self.take_network(w, id, *from, item, *count)? } else { w.take_sturdiest(id, *from, Face::Up, item, *count)? };
                self.settle(i, *from, item, *count);
                if got == 0 {
                    return Err(Reason::WaitingFor(item.clone()));
                }
                let held = w.cargo(id).get(item).copied().unwrap_or(0);
                self.ledger_took(id, *from, item, got, now, held, 0);
                self.note_collected(i, w, *from, item);
                Ok(true)
            }
            Action::TakeWorn { from, item } => {
                let got = w.take_worn(id, *from, Face::Up, item, 1)?;
                self.settle(i, *from, item, 1);
                if got == 0 {
                    return Err(Reason::WaitingFor(item.clone()));
                }
                let held = w.cargo(id).get(item).copied().unwrap_or(0);
                self.ledger_took(id, *from, item, got, now, held, 0);
                self.note_collected(i, w, *from, item);
                Ok(true)
            }
            Action::PutOverflow { to, item, index, identity } => {
                if !self.rt.stockpiles.contains(to) || !self.accepts(*to, item) || (w.is_colony_storage(*to) && !self.may_use_colony_chest(w, *to)) {
                    return Err(Reason::Refused("storage unavailable".into()));
                }
                if w.cargo_overflow(id).get(*index).is_none_or(|(current, fingerprint)| current != item || fingerprint.as_deref() != Some(identity.as_slice())) { return Ok(true); }
                let moved = w.put_overflow(id, *to, *index, identity)?;
                if moved == 0 { Err(Reason::NoStorageSpace) } else {
                    self.ledger_put(id, *to, item, moved, now);
                    self.note_stored(i, w, *to, item);
                    Ok(true)
                }
            }
            Action::CraftDone { job, step } => {
                self.finish_craft_step(*job, *step);
                Ok(true)
            }
            Action::MachineRun { run } => {
                let at = self.colonists[i].task.as_ref().and_then(|t| t.stages.front()).map(|s| s.at).ok_or(Reason::NoStation)?;
                self.work_machine_run(i, w, *run, at, now)
            }
            Action::Put { to, face, item, count } => {
                let have = w.cargo(id).get(item).copied().unwrap_or(0);
                let want = (*count).min(have);
                if want == 0 {
                    return Ok(true);
                }
                let moved = if self.is_terminal(*to) { self.put_network(w, id, *to, item, want)? } else { w.put(id, *to, *face, item, want)? };
                if moved > 0 {
                    self.ledger_put(id, *to, item, moved, now);
                    self.note_stored(i, w, *to, item);
                }
                if moved > 0 && (self.rt.stations.contains(to) || self.rt.smelters.contains(to)) {
                    if *face == Face::Up {
                        self.note_furnace_loaded(item, moved);
                    }
                    self.heating.note_activity(*to, now);
                }
                if moved == 0 { Err(Reason::NoStorageSpace) } else { Ok(true) }
            }
            Action::SwapBlock { pos, item, block, yaw, props, tool } => self.swap_block(i, w, *pos, item, block, *yaw, props, *tool),
            Action::Place { pos, item, block, yaw, props } => {
                self.block_order_guard(i, w, *pos)?;
                if w.cargo(id).get(item).copied().unwrap_or(0) == 0 {
                    return Err(Reason::WaitingFor(item.clone()));
                }
                // Nobody is walled in: the block waits until the cell is free of colonists.
                // A ladder or a torch walls no one in, and a miner may need the ladder where it stands.
                let walls = !matches!(block.as_str(), "minecraft:ladder" | "minecraft:torch");
                if walls && self.colonists.iter().any(|c| w.colonist_pos(c.id).is_some_and(|p| in_cell(p, *pos))) {
                    return Err(Reason::Refused("someone stands there".into()));
                }
                if let Some(TaskKind::Job(JobKey::Sculpt { order })) = self.colonists[i].task.as_ref().map(|t| &t.kind) {
                    let o = self.studio.orders.iter().find(|o| o.id == *order).ok_or_else(|| Reason::Refused("order withdrawn".into()))?;
                    let mat = super::sculpture_materials::resolve_or_category(o.material_id.as_deref(), o.material);
                    w.place_material_sculpture(id, *pos, item, &mat.id, *yaw, props)?;
                    self.sculpture_placed(i, *pos, now, w);
                    return Ok(true);
                }
                let building = matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Place { .. } | JobKey::Fill { .. })));
                let block = if block.is_empty() { item } else { block };
                let already_placed = self.rt.rules.task_queue && building
                    && w.block(*pos).id().is_some_and(|id| blueprint::stands(w, *pos, id, block));
                super::construction::put_block(w, id, building, &super::construction::Placing { pos: *pos, item, block, yaw: *yaw, props })?;
                if already_placed {
                    // The last survey may already have accounted for a player placement.
                    self.rt.last_plan = None;
                } else if self.rt.rules.task_queue && building {
                    if let Some(TaskKind::Job(key)) = self.colonists[i].task.as_ref().map(|t| &t.kind) {
                        if let Some(n) = super::task_queue::order_of(key).and_then(|o| self.rt.demand.get_mut(&o))
                            .and_then(|d| d.remaining.get_mut(item)).filter(|n| **n > 0) {
                            *n -= 1;
                            if let Some(total) = self.rt.build_wanted.get_mut(item) { *total = total.saturating_sub(1); }
                        }
                    }
                }
                if building { self.colonists[i].title_progress.record("blocks_built", 1, now / 24_000); }
                if self.damage.contains(*pos) && matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::BlockOrder { .. }))) {
                    self.redesign(&*w, *pos);
                }
                // REPAIR-RP4: the repaired cell stands as recorded at once.
                if self.note_builder(i) {
                    self.refill(w, *pos, true);
                }
                Ok(true)
            }
            Action::Turn { pos } => {
                self.note_builder(i);
                self.refill(w, *pos, true);
                Ok(true)
            }
            Action::Harvest { pos } => {
                let before = w.cargo(id);
                w.harvest(id, *pos)?;
                self.picked_lots(id, &before, &w.cargo(id), now);
                self.blight_harvested(*pos);
                self.colonists[i].record_harvest(now);
                Ok(true)
            },
            Action::Fish { water } => self.do_fish(i, w, *water),
            // FILTH-FL4
            Action::Clean { pos } => self.scrub(i, w, *pos, now),
            Action::Break { pos, tool } => {
                self.block_order_guard(i, w, *pos)?;
                let before = w.block(*pos).id().map(str::to_owned);
                let digging = matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Dig { .. })));
                if let Some(id) = before.as_deref().filter(|_| digging) {
                    if super::infest::sites::meets_nest(self, *pos, id, &|p| w.block(p).id().map(str::to_owned)) {
                        return Err(Reason::InsectsInRock);
                    }
                }
                let held = match tool {
                    Some(kind) => Some(self.ready_break_tool(i, w, *kind, before.as_deref())?),
                    None => None,
                };
                let chop = matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Chop { .. })));
                let log = if chop { before.clone() } else { None };
                let filth = w.filth_at(*pos);
                let is_foundry_ore = before.as_deref().is_some_and(super::ores::is_ore_block);
                if is_foundry_ore {
                    w.set_active_mining_skill(Some(self.colonists[i].skill(Work::Mine)));
                }
                let ordered = matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::BlockOrder { .. })));
                // An ordered break of a building's block is a player's break: it leaves a ghost (the crew's own break is excused).
                let recorded = ordered && self.damage(&*w, *pos, super::damage::Cause::Player);
                let res = w.break_with(id, *pos, held.as_deref());
                if recorded && res.is_err() {
                    self.refill(w, *pos, false);
                }
                if is_foundry_ore {
                    w.set_active_mining_skill(None);
                }
                res?;
                if let Some(before) = before.as_deref().filter(|_| digging) {
                    super::infest::event::mined(self, *pos, before, now, w.peaceful());
                    super::mine_shaft::dug(self, w, *pos, before);
                    super::quarry::dug(self, *pos, before);
                }
                if let (Some(TaskKind::Job(job)), Some(before)) = (self.colonists[i].task.as_ref().map(|t| t.kind.clone()), before) {
                    self.rubble_of(w, &job, *pos, &before);
                }
                if let Some(tool) = &held {
                    if w.equipment(id).get(&Slot::MainHand) != Some(tool) && !w.cargo(id).contains_key(tool) {
                        self.rt.filth.sources.broken.push(id);
                    }
                }
                // FILTH-FL3: a cleaned cell shows in its room at once.
                if let Some((kind, _)) = filth {
                    self.rt.rooms.adjust(*pos, Some(kind.id()), None);
                }
                if let Some(log) = log {
                    self.felled(id, *pos, &log, w, held.as_deref());
                }
                Ok(true)
            }
            Action::UseOn { pos, item } => {
                if w.cargo(id).get(item).copied().unwrap_or(0) == 0 {
                    return Err(Reason::WaitingFor(item.clone()));
                }
                if item == super::mobs::GUANO {
                    return super::mobs::guano::fertilise(self, w, id, *pos);
                }
                w.use_on(id, *pos, item).map(|_| true)
            }
            Action::Refuel { pos, item } => {
                if w.cargo(id).get(item).copied().unwrap_or(0) == 0 {
                    return Err(Reason::WaitingFor(item.clone()));
                }
                w.use_on(id, *pos, item)?;
                self.heating.add_fuel(*pos, item, 1);
                Ok(true)
            }
            Action::UseTool { pos, tool } => {
                let held = self.ready_tool(id, w, *tool)?;
                w.use_on(id, *pos, &held).map(|_| true)
            }
            Action::Eat { item } => {
                let stew = w.stew_effects(id, item);
                let gained = w.eat(id, item)?;
                let sat = super::research_effects::saturation_mult(self);
                let (food, saturation) = super::food::portion(item, self.rt.rules.food_rebalance).unwrap_or((gained as f32, 0.0));
                self.ate(i, item, now);
                self.food_effects(i, w, item, stew);
                let c = &mut self.colonists[i];
                c.feed(food * 5.0 * sat, saturation * 5.0 * sat);
                c.recreation.on_eat(item);
                // Meals together make friends.
                let here = w.colonist_pos(id);
                let near: Vec<ColonistId> = self
                    .colonists
                    .iter()
                    .filter(|o| o.id != id && matches!(o.task.as_ref().map(|t| &t.kind), Some(TaskKind::Eat)))
                    .filter(|o| match (here, w.colonist_pos(o.id)) {
                        (Some(a), Some(b)) => dist2(a, block_of(b)) < 64.0,
                        _ => false,
                    })
                    .map(|o| o.id)
                    .collect();
                for o in near {
                    self.bond(id, o, 2, CauseKind::Meal, now);
                }
                Ok(true)
            }
            Action::Sleep { bed } => {
                self.colonists[i].last_slept = now;
                w.sleep(id, Some(*bed)).map(|_| true)
            }
            Action::Equip { slot, item } => {
                if w.cargo(id).get(item).copied().unwrap_or(0) == 0 {
                    return Err(Reason::WaitingFor(item.clone()));
                }
                super::hand_use::equip(&self.colonists[i].body, w, id, *slot, Some(item), super::hand_use::threshold(&self.rt.rules)).map(|_| true)
            }
            Action::Unequip { slot } => {
                if w.equipment(id).contains_key(slot) {
                    w.equip(id, *slot, None)?;
                }
                Ok(true)
            }
            Action::PickUp { handle } => {
                let got = match self.edge_reach(i, &*w, *handle) {
                    Some(from) => {
                        let apart = |(a, b): (Vec3, Vec3)| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt();
                        let reach = w.colonist_pos(id).zip(w.loose_position(*handle, block_of(from))).map_or(0.0, apart);
                        log::info!("foundry: {}: colonist c{} takes an item from the edge of its cell, reach {reach:.2}", self.name, id.0);
                        w.pick_up_from(id, *handle, from)?
                    }
                    None => w.pick_up(id, *handle)?,
                };
                if got == 0 {
                    return Err(Reason::NoStorageSpace);
                }
                Ok(true)
            }
            Action::Attack { target } => {
                super::hand_use::check_equip(&self.colonists[i].body, Slot::MainHand, Some("weapon"), super::hand_use::threshold(&self.rt.rules))?;
                // Guards hold their best weapon.
                if let Some(weapon) = w.cargo(id).keys().filter_map(|k| melee_rank(w, k).map(|rank| (rank, k))).max_by_key(|(rank, _)| *rank).map(|(_, k)| k.clone()) {
                    let held = w.equipment(id).get(&Slot::MainHand).cloned();
                    if held.as_deref().and_then(|h| melee_rank(w, h)) < melee_rank(w, &weapon) {
                        let _ = super::hand_use::equip(&self.colonists[i].body, w, id, Slot::MainHand, Some(&weapon), super::hand_use::threshold(&self.rt.rules));
                    }
                }
                // A hunter's or guard's kill: no knock-out roll.
                let hunt = matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Hunt { .. })));
                w.mark_kill(*target, super::animals::corpse::keeps_corpse(self, hunt));
                self.raid_ai.fates.attackers.insert(*target, id);
                self.lower_shield(i, w);
                self.rt.hopped.remove(&id);
                w.attack_with_body(id, *target, &self.colonists[i].body, super::hand_use::threshold(&self.rt.rules))?;
                Ok(false)
            }
            Action::Interact { target, item } => {
                if ToolKind::Shears.matches(item) {
                    let held = self.ready_tool(id, w, ToolKind::Shears)?;
                    return w.interact(id, *target, &held).map(|_| true);
                }
                if w.cargo(id).get(item).copied().unwrap_or(0) == 0 {
                    return Err(Reason::WaitingFor(item.clone()));
                }
                w.interact(id, *target, item).map(|_| true)
            }
            Action::TendGuest { guest, item } => self.tend_guest(i, w, *guest, item, now),
            Action::Treat { patient, item, step, of } => {
                let patient = ColonistId(*patient);
                let Some(p) = self.index(patient) else { return Ok(true) };
                let medicine = super::body::Medicine::of_item(item);
                if !self.medicine_policy_of(&self.colonists[p]).allows(medicine) {
                    return Err(Reason::Refused("medicine rule changed".into()));
                }
                if !item.is_empty() && *step == 0 {
                    if self.colonists[p].body.needing_tend().is_empty() {
                        return Err(Reason::Refused("nothing to tend".into()));
                    }
                    w.consume(id, item).map_err(|_| Reason::WaitingFor(item.clone()))?;
                }
                let skill = self.colonists[i].skill(Work::Doctor);
                let mut ctx = super::body::TendCtx { room_factor: self.tend_room_factor(w, p), ..self.tend_ctx(i, p) };
                ctx.bed_bonus += self.tend_light(w, p) + super::surgery::tend_room_quality(self.tend_room_cleanliness(w, p).flatten());
                let min_skill = self.rt.rules.self_tend_min_skill.max(0) as u32;
                let own = if p == i { self.own_care(i, now).first().copied() } else { None };
                let c = &mut self.colonists[p];
                if p != i {
                    if let Some(worst) = c.body.needing_tend().first().copied() {
                        c.body.tend(&mut c.body_rng, worst.part, worst.injury, skill, medicine, ctx);
                    }
                } else {
                    if skill < min_skill {
                        c.body.bandage();
                    }
                    if let Some(worst) = own {
                        c.body.tend(&mut c.body_rng, worst.part, worst.injury, skill, medicine, ctx);
                    }
                }
                self.sync_body(p, w, now);
                let healer = self.colonists[i].name.clone();
                let name = self.colonists[p].name.clone();
                self.colonists[i].status = line!("status.foundry_settlements.tending", "Tending %s (%s/%s)", name, *step as u32 + 1, *of as u32);
                if *step + 1 >= *of && p != i {
                    self.colonists[i].title_progress.record("patients_treated", 1, now / 24_000);
                    self.colonists[p].memory.record(now, EventKind::Treated { by: healer });
                    self.note_visit(i, p);
                    self.bond(id, patient, 5, CauseKind::Care, now);
                }
                Ok(true)
            }
            Action::Revive { corpse, pos } => {
                if self.colonists[i].priorities.get(Work::Doctor).is_none()
                    || !matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Revive { corpse: target })) if target == corpse)
                    || self.revival_job(*corpse, self.revival_marks.contains(corpse), 1, w).is_none()
                    || !self.corpses.iter().any(|c| c.id == *corpse && c.pos == *pos)
                {
                    return Err(Reason::Refused("revival unavailable".into()));
                }
                if w.cargo(id).get(super::revival::SERUM_ITEM).copied().unwrap_or(0) == 0 {
                    return Err(Reason::WaitingFor(super::revival::SERUM_ITEM.into()));
                }
                w.revive_doctor(self, id, *corpse, *pos, now)?;
                Ok(true)
            }
            Action::Operate { patient, bill } => self.do_operate(i, w, *patient, *bill, now),
            Action::OperateCorpse { corpse, bill } => self.do_operate_corpse(i, w, *corpse, *bill, now),
            Action::Fabricate { bill, recipe } => {
                let done = self.do_fabricate(i, w, *bill, recipe)?;
                if done {
                    self.note_made(i, w, &recipe.output);
                    self.device_crafted(i, w, &recipe.output, now);
                }
                Ok(done)
            }
            Action::BillCraft { bill, recipe, runs, fuel } => self.do_bill(i, w, *bill, recipe, *runs, fuel.as_ref(), now),
            Action::BillDrop { item, count } => {
                let at = w.colonist_pos(id).map(block_of).ok_or(Reason::Unloaded)?;
                let dropped = w.drop_cargo(id, at, item, *count)?;
                if dropped > 0 {
                    self.note_far_drop(at);
                }
                Ok(true)
            }
            Action::Craft { recipe } => {
                for (item, n) in &recipe.inputs {
                    if w.cargo(id).get(item).copied().unwrap_or(0) < *n {
                        return Err(Reason::WaitingFor(item.clone()));
                    }
                }
                if let Some(TaskKind::Job(JobKey::Sculpt { order })) = self.colonists[i].task.as_ref().map(|t| &t.kind) {
                    let o = self.studio.orders.iter().find(|o| o.id == *order).ok_or_else(|| Reason::Refused("order withdrawn".into()))?;
                    let mat = super::sculpture_materials::resolve_or_category(o.material_id.as_deref(), o.material);
                    w.craft_material_sculpture(id, recipe, &mat.id)?;
                    self.note_made(i, w, &recipe.output);
                    return Ok(true);
                }
                w.craft(id, recipe)?;
                self.note_made(i, w, &recipe.output);
                self.garment_crafted(i, w, &recipe.output, now);
                self.sew_order_crafted(i, &recipe.output);
                self.loom_order_crafted(i, recipe);
                self.arcana_crafted(i, recipe);
                self.smith_crafted(i, recipe);
                self.armour_order_crafted(i, &recipe.output);
                self.tool_made(&recipe.output);
                Ok(true)
            }
            Action::Study { .. } => {
                w.consume(id, "minecraft:paper")?;
                let level = self.colonists[i].skill(Work::Research);
                let gain = super::modules::study_gain(self, 2 + level / 2);
                for done in super::research_tree::study(self, gain) {
                    let name = super::research_tree::tree().node(&done).map_or(done.clone(), |n| n.name.clone());
                    self.colonists[i].memory.record(now, EventKind::Perk { name: format!("the {name} research") });
                }
                Ok(true)
            }
            Action::Hold | Action::Watch => Ok(true),
            Action::Recreate { activity } => self.play(i, w, *activity, now),
            Action::Deposit => Ok(true),
            Action::Dress { garment } => self.do_dress(i, w, *garment),
            Action::Undress { garment } => self.do_undress(i, w, *garment),
            Action::WearGear { gear } => self.do_wear_gear(i, w, *gear, now),
            Action::ShedGear => self.do_shed_gear(i, w),
            Action::Feed { patient, item } => self.serve_meal(i, w, ColonistId(*patient), item, now),
            Action::Carry { patient, to } => self.carry_downed(i, w, ColonistId(*patient), *to, now),
            Action::TakePart { pos } => self.do_take_part(i, w, *pos, now),
            Action::PlacePart { pos } => self.do_place_part(i, w, *pos, now),
            Action::Haul { corpse, to, grave } => self.haul_corpse(id, w, *corpse, *to, *grave, now),
            Action::Strip { corpse } => self.finish_strip(*corpse, w),
            Action::BatterySwapPickup { swap } => {
                w.battery_swap_pickup(self.colonists[i].uuid, swap)?;
                Ok(true)
            }
            Action::BatterySwap { swap } => {
                w.battery_swap(self.colonists[i].uuid, swap)?;
                Ok(true)
            }
            Action::ServiceConverter { pos } => {
                w.service_converter(*pos)?;
                Ok(true)
            }
            Action::RearmDefence { .. } | Action::FireMortar { .. } => super::defences::act(self, i, w, action, now),
            Action::BatterySwapReturn { swap } => {
                w.battery_swap_return(self.colonists[i].uuid, swap)?;
                Ok(true)
            }
            // FIRE-F4
            Action::Beat { pos } => self.do_beat(i, w, super::fire::BeatTarget::Fire(*pos)),
            Action::BeatOut { who } => self.do_beat(i, w, super::fire::BeatTarget::Colonist(ColonistId(*who))),
            Action::Splash { pos } => self.do_splash(i, w, *pos),
            Action::FillBucket { water } => self.do_fill(i, w, *water),
            // ANIMALS
            Action::TameAnimal { .. }
            | Action::TrainAnimal { .. }
            | Action::FeedAnimal { .. }
            | Action::StockFeed { .. }
            | Action::GatherProduct { .. }
            | Action::Leash { .. }
            | Action::Unleash { .. }
            | Action::SlaughterAnimal { .. }
            | Action::CarryAnimal { .. }
            | Action::LayAnimal { .. }
            | Action::ButcherAnimal { .. } => super::animals::act(self, i, w, action, now),
            Action::Smash { .. } => super::infest::act(self, i, w, action, now),
            Action::PackLoad { .. }
            | Action::PackUnload { .. }
            | Action::HiveHarvest { .. }
            | Action::BreedBees { .. }
            | Action::CureMob { .. }
            | Action::RepairGolem { .. }
            | Action::BuildGolem { .. } => super::mobs::act(self, i, w, action, now),
            Action::PackCaravan { .. } => super::caravan::act(self, i, w, action, now),
        }
    }

    /// The colonist's tool of `kind` meeting `min_tier`: in hand already, or the best qualifying one from cargo.
    pub(crate) fn ready_tool_tier(&mut self, id: ColonistId, w: &mut dyn World, kind: ToolKind, min_tier: super::ores::ToolTier, block: &str) -> Result<String, Reason> {
        let i = self.index(id).ok_or_else(|| Reason::Refused("no crew hands".into()))?;
        super::hand_use::check_equip(&self.colonists[i].body, Slot::MainHand, Some("tool"), super::hand_use::threshold(&self.rt.rules))?;
        let qualifies = |w: &dyn World, item: &str| kind.matches(item) && super::dig_time::harvests(w, item, block, min_tier);
        let held = w.equipment(id).get(&Slot::MainHand).cloned();
        if let Some(h) = held.filter(|h| qualifies(&*w, h)) {
            return Ok(h);
        }
        let best = w.cargo(id).keys().filter(|k| qualifies(&*w, k)).max_by_key(|k| gear_rank(k)).cloned();
        match best {
            Some(tool) => {
                let _ = super::hand_use::equip(&self.colonists[i].body, w, id, Slot::MainHand, Some(&tool), super::hand_use::threshold(&self.rt.rules));
                Ok(tool)
            }
            None => {
                *self.rt.tool_demand.entry(kind).or_default() += 1;
                Err(Reason::NoTool(tier_tool_name(kind, min_tier).into()))
            }
        }
    }

    /// Digging work: vanilla damage per tick with the tool in hand; None for other work or unknown destroy time.
    fn vanilla_dig_progress(&mut self, i: usize, w: &mut dyn World, stage: &Stage) -> Option<f32> {
        let Action::Break { pos, tool } = &stage.action else { return None };
        let dig = matches!(self.colonists[i].task.as_ref().map(|t| &t.kind),
            Some(TaskKind::Job(JobKey::BlockOrder { .. } | JobKey::Dig { .. } | JobKey::Chop { .. } | JobKey::Clear { .. })));
        if !dig {
            return None;
        }
        let id = self.colonists[i].id;
        let block = w.block(*pos).id().map(str::to_owned)?;
        let held = match tool {
            Some(kind) => self.ready_break_tool(i, w, *kind, Some(&block)).ok(),
            None => None,
        };
        let env = w.dig_env(id, *pos, held.as_deref())?;
        super::dig_time::progress_per_tick(super::dig_time::break_rule(w, &block), held.as_deref(), &env)
    }

    /// Puts in hand the `kind` tool that breaks `block`: a block order and a mine building's cell by
    /// the break rule, other digs by the ore tier.
    pub(crate) fn ready_break_tool(&mut self, i: usize, w: &mut dyn World, kind: ToolKind, block: Option<&str>) -> Result<String, Reason> {
        let id = self.colonists[i].id;
        let ordered = match self.colonists[i].task.as_ref().map(|t| &t.kind) {
            Some(TaskKind::Job(JobKey::BlockOrder { .. })) => true,
            Some(TaskKind::Job(JobKey::Dig { pos })) => super::mine_shaft::dig_stand(self, w, *pos).is_some() || super::quarry::dig_stand(self, w, *pos).is_some(),
            _ => false,
        };
        let tier = block.and_then(|b| {
            let tier = if ordered { super::dig_time::break_rule(w, b).drop_tier } else { super::ores::min_tool_tier(b) };
            tier.map(|t| (t, b))
        });
        match tier {
            Some((tier, block)) => self.ready_tool_tier(id, w, kind, tier, block),
            None => self.ready_tool(id, w, kind),
        }
    }

    /// A block order that no longer stands: the colonist gives it up and stores what it fetched for it.
    fn drop_block_order(&mut self, i: usize, w: &mut dyn World, reason: Reason, now: u64) {
        let fetched = self.colonists[i].task.as_ref().and_then(|t| t.stages.iter().find_map(|s| match &s.action {
            Action::Place { item, .. } => Some(item.clone()),
            _ => None,
        }));
        self.fail(i, reason, now);
        let Some(item) = fetched else { return };
        let n = w.cargo(self.colonists[i].id).get(&item).copied().unwrap_or(0);
        if n == 0 {
            return;
        }
        let mut give = Counts::new();
        give.insert(item, n);
        if let Some(task) = self.plan_deposit(&*w, self.colonists[i].id, &give, &[], now) {
            self.colonists[i].task = Some(task);
            self.colonists[i].status = line!("status.foundry_settlements.storing_cargo", "Storing cargo");
        }
    }

    /// The colonist's tool of `kind`: in hand already, or the best one it carries put in its hand.
    pub(crate) fn ready_tool(&mut self, id: ColonistId, w: &mut dyn World, kind: ToolKind) -> Result<String, Reason> {
        let i = self.index(id).ok_or_else(|| Reason::Refused("no crew hands".into()))?;
        super::hand_use::check_equip(&self.colonists[i].body, Slot::MainHand, Some("tool"), super::hand_use::threshold(&self.rt.rules))?;
        let held = w.equipment(id).get(&Slot::MainHand).cloned();
        if let Some(h) = held.filter(|h| kind.matches(h)) {
            return Ok(h);
        }
        let best = w.cargo(id).keys().filter(|k| kind.matches(k)).max_by_key(|k| gear_rank(k)).cloned();
        match best {
            Some(tool) => {
                // Shown in hand where the world supports it; carried otherwise.
                let _ = super::hand_use::equip(&self.colonists[i].body, w, id, Slot::MainHand, Some(&tool), super::hand_use::threshold(&self.rt.rules));
                Ok(tool)
            }
            None => {
                *self.rt.tool_demand.entry(kind).or_default() += 1;
                Err(Reason::NoTool(kind.name().into()))
            }
        }
    }

    /// A Take stage ran: its reservation is settled whatever it moved.
    pub(crate) fn settle(&mut self, i: usize, from: Pos, item: &str, count: u32) {
        let mut release = 0;
        if let Some(task) = self.colonists[i].task.as_mut() {
            if let Some(k) = task.reserved.iter().position(|r| r.0 == from && r.1 == item) {
                let r = &mut task.reserved[k];
                release = r.2.min(count);
                r.2 -= release;
                if r.2 == 0 {
                    task.reserved.remove(k);
                }
            }
        }
        self.unreserve(from, item, release);
    }

    fn finish(&mut self, i: usize, now: u64) {
        let kind = self.colonists[i].task.as_ref().map(|t| t.kind.clone());
        if let Some(TaskKind::Job(key)) = kind {
            let extra = self.colonists[i].task.as_ref().map(|t| t.extra.clone()).unwrap_or_default();
            for k in std::iter::once(&key).chain(extra.iter()) {
                self.rt.attempts.remove(k);
                // A courier load put down: it counts until the sister site plans again.
                if let (JobKey::Courier { site, item }, Some(count)) = (k, self.rt.loads.remove(k)) {
                    self.rt.sent.push((site.clone(), item.clone(), count, now));
                }
                // Done: it leaves the board now, not at the next planning pass.
                self.rt.board.retain(|j| j.key != *k);
            }
            // A patrolled post rests a while so guards walk the round.
            if matches!(key, JobKey::Patrol { .. }) {
                self.rt.backoff.insert(key.clone(), (now + 600, Reason::Refused("patrolled".into())));
            }
            if let JobKey::Place { .. } | JobKey::Clear { .. } | JobKey::Fill { .. } = &key {
                self.rt.dispatch_now = true;
            }
            self.gain(i, key.work(), 1 + extra.len() as u32, now);
            if let Some(at) = self.colonists[i].task.as_ref().and_then(|t| t.last_at) {
                self.note_mentored_work(i, key.work(), at, now);
            }
            self.colonists[i].last_work = Some(key.work());
            self.worked_beside(i, now);
        }
        // #676: the next task starts in the tick this one ends, not at the next dispatch pass.
        self.rt.dispatch_now |= self.rt.rules.task_queue;
        self.abort(i);
        self.colonists[i].status = idle();
    }

    /// Counts colonist `i` among the builders of the order it works; whether that order is a repair of ghosts.
    fn note_builder(&mut self, i: usize) -> bool {
        let id = self.colonists[i].id;
        let Some(TaskKind::Job(JobKey::Place { order, .. } | JobKey::Fill { order, .. })) = self.colonists[i].task.as_ref().map(|t| &t.kind) else { return false };
        let order = *order;
        let Some(o) = self.orders.iter_mut().find(|o| o.id == order) else { return false };
        if !o.builders.contains(&id) {
            o.builders.push(id);
        }
        o.ghosts
    }

    /// Remembers a container that failed the current stage, so the next plan picks another one or
    /// goes on without: a store trip has no job to back off, and would be planned again at once.
    fn note_bad_store(&mut self, i: usize, reason: &Reason, now: u64) {
        let id = self.colonists[i].id;
        let Some(stage) = self.colonists[i].task.as_ref().and_then(|t| t.stages.front()) else { return };
        let (store, put) = match &stage.action {
            Action::Put { to, item, .. } | Action::PutOverflow { to, item, .. } => (*to, Some(item.clone())),
            Action::Take { from, .. } | Action::TakeWorn { from, .. } | Action::TakeSturdiest { from, .. } => (*from, None),
            _ => return,
        };
        match (reason, put) {
            (Reason::NoPath, _) => {
                self.rt.no_path.insert((id, store), now + STORE_RETRY);
            }
            (Reason::NoStorageSpace | Reason::NoStation | Reason::Refused(_), Some(item)) => {
                self.rt.no_room.insert((store, item), now + STORE_RETRY);
            }
            _ => {}
        }
    }

    pub(crate) fn fail(&mut self, i: usize, reason: Reason, now: u64) {
        let clearing = matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::ClearSite { .. })));
        let reason = if clearing && reason == Reason::NoPath { Reason::NoPathToHive } else { reason };
        if matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(k)) if super::task_queue::queueable(k)) {
            self.note_bypass(i, super::task_queue::Bypass::Fail);
        }
        self.note_bad_store(i, &reason, now);
        // #192: a post that cannot be reached is given up; it holds where it stands.
        if self.colonists[i].task.as_ref().is_some_and(|t| t.kind == TaskKind::Draft) {
            if self.skip_draft_medicine(i, now) {
                return;
            }
            self.colonists[i].draft_order = None;
        }
        if let Some(TaskKind::TendGuest { guest }) = self.colonists[i].task.as_ref().map(|t| &t.kind) {
            self.rt.guest_retry.insert(*guest, now + BACKOFF_TICKS);
        }
        if reason == Reason::NoPath && matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Eat)) {
            self.rt.eat_retry.insert(self.colonists[i].id, now + BACKOFF_TICKS);
        }
        if let Some(task) = self.colonists[i].task.as_ref().filter(|t| matches!(t.kind, TaskKind::Recreate { .. })) {
            if let Some(patient) = task.stages.iter().find_map(|s| match s.action { Action::Feed { patient, .. } => Some(ColonistId(patient)), _ => None }) {
                self.rt.meal_retry.insert(patient, now + BACKOFF_TICKS);
            }
        }
        if reason == Reason::NoPath && matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Sleep)) {
            self.rt.sleep_retry.insert(self.colonists[i].id, now + BACKOFF_TICKS);
        }
        if let Some(TaskKind::Job(key)) = self.colonists[i].task.as_ref().map(|t| t.kind.clone()) {
            self.report_failure(i, Some(&key), &reason);
            if matches!(key, JobKey::Place { .. } | JobKey::Clear { .. } | JobKey::Fill { .. }) {
                *self.rt.attempts.entry(key.clone()).or_default() += 1;
            }
            // FIRE-F4: a fire doesn't wait 20 s; only this fighter leaves it a moment.
            if super::fire_fighting::is_fire_work(&key) {
                self.fight_failed(i, &key, now);
            } else if !matches!(key, JobKey::Defend { .. }) && !self.defer_shortage(i, &key, &reason, now) {
                self.rt.backoff.insert(key, (now + BACKOFF_TICKS, reason.clone()));
            }
        } else {
            self.report_failure(i, None, &reason);
        }
        self.abort(i);
    }

    /// XP for confirmed work; level-ups and perks go into memory.
    pub(crate) fn gain(&mut self, i: usize, work: Work, n: u32, now: u64) {
        self.gain_at_least(i, work, n, 0, now);
    }

    /// [`Camp::gain`] that awards no fewer than `floor` XP after the learning multipliers.
    pub(crate) fn gain_at_least(&mut self, i: usize, work: Work, n: u32, floor: u32, now: u64) {
        let xp = super::research_effects::xp_mult(self);
        let passion_mult = self.colonists[i].passions.xp_mult(work, &self.rt.rules);
        let c = &mut self.colonists[i];
        if !matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Recreate { .. })) {
            c.thoughts.on_work(c.passions.get(work), &self.rt.rules, now, &c.traits);
        }
        c.fading.practised(work);
        let before = c.skill(work);
        // Learning speed: whole points, and the fraction by a roll seeded from the XP so far.
        let total = n as f32 * traits::learn_mult(&c.traits) * passion_mult * xp * c.body.learning_mult();
        let roll = (super::fishing::mix(u64::from(c.xp.0[work.index()]) ^ now << 32) >> 54) as f32 / 1024.0;
        let n = (total.floor() as u32 + u32::from(roll < total.fract())).max(floor);
        c.xp.0[work.index()] += n;
        let after = c.skill(work);
        for level in (before + 1)..=after {
            c.memory.record(now, EventKind::LevelUp { work, level });
            if let Some(perk) = people::perk(work, level) {
                if !c.perks.iter().any(|p| p == perk) {
                    c.perks.push(perk.to_owned());
                    c.memory.record(now, EventKind::Perk { name: perk.to_owned() });
                }
            }
        }
    }

    /// Colonists who finish work near each other at about the same time grow closer.
    fn worked_beside(&mut self, i: usize, now: u64) {
        let id = self.colonists[i].id;
        let Some(here) = self.colonists[i].task.as_ref().and_then(|t| t.last_at.or_else(|| t.stages.back().map(|s| s.at))) else {
            return;
        };
        let near: Vec<ColonistId> = self
            .rt
            .last_done
            .iter()
            .filter(|(o, (t, p))| **o != id && now.saturating_sub(*t) <= 200 && manhattan(*p, here) <= 8)
            .map(|(o, _)| *o)
            .collect();
        for o in near {
            // A chat, now and then a quarrel (5%, more often with an abrasive or bloodthirsty one).
            let sour = |c: &Colonist| traits::quarrel_mult(&c.traits);
            let m = self.index(o).map_or(1.0, |j| sour(&self.colonists[j]).max(sour(&self.colonists[i])));
            let roll = ((now ^ (id.0 as u64) << 20 ^ (o.0 as u64) << 40).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 54) as f32 / 1024.0;
            let (delta, why) = if roll < 0.05 * m { (-3, CauseKind::Quarrel) } else { (1, CauseKind::Worked) };
            self.bond(id, o, delta, why, now);
        }
        self.rt.last_done.insert(id, (now, here));
    }

    /// Changes the bond between two colonists both ways (traits scale it); records new friends and rivals.
    pub fn bond(&mut self, a: ColonistId, b: ColonistId, delta: i32, why: CauseKind, now: u64) {
        let (Some(ia), Some(ib)) = (self.index(a), self.index(b)) else { return };
        let both_prickly = self.colonists[ia].has(Trait::Abrasive) && self.colonists[ib].has(Trait::Abrasive);
        for (x, y) in [(ia, ib), (ib, ia)] {
            let other = self.colonists[y].name.clone();
            let oid = self.colonists[y].id.0;
            // What the other is like: looks, voice, kind words, and a hard worker's view of a slacker.
            let other_traits = self.colonists[y].traits.clone();
            let c = &mut self.colonists[x];
            let mut d = delta;
            if both_prickly {
                d = -delta;
            } else if c.has(Trait::Kind) {
                d *= 2;
            } else if c.has(Trait::Abrasive) && d > 0 {
                d = (d / 2).max(0);
            }
            d += traits::appeal(&other_traits) + traits::work_ethic_opinion(&other_traits, &c.traits);
            if c.has(Trait::Psychopath) && d > 0 {
                d = 0;
            }
            if d != 0 {
                c.bonds.note(oid, why, now);
            }
            match c.bonds.adjust_colonist(oid, d) {
                Some(people::Standing::Friend) => c.memory.record(now, EventKind::Friend { name: other }),
                Some(people::Standing::Rival) => c.memory.record(now, EventKind::Rival { name: other }),
                _ => {}
            }
        }
    }

    /// LIGHT1: updates every colonist's tracked carried-light level, kind, and offhand item.
    pub fn refresh_carried_lights(&mut self, w: &dyn World) {
        let updated: Vec<Option<super::lights::CarriedLight>> = self
            .colonists
            .iter()
            .map(|c| super::lights::colonist_carried_light(self, c, w))
            .collect();
        for (c, cl) in self.colonists.iter_mut().zip(updated) {
            match cl {
                Some(l) => {
                    c.carried_light = l.level;
                    c.carried_light_kind = Some(l.kind);
                    c.carried_light_item = l.offhand_item;
                }
                None => {
                    c.carried_light = 0;
                    c.carried_light_kind = None;
                    c.carried_light_item = None;
                }
            }
        }
    }

    /// LIGHT1: effective gameplay light level (0..=15) at `at`, combining world light and carried lights.
    pub fn effective_light_level(&self, w: &dyn World, at: Pos) -> Option<u8> {
        let ambient = w.light_level(at)?;
        let sources = super::lights::camp_light_sources(self, w);
        Some(super::lights::effective_light_level(ambient, at, &sources))
    }

    /// LIGHT1: effective normalized gameplay light (0.0..=1.0) at `at` (used by surgery).
    pub fn effective_light_at(&self, w: &dyn World, at: Pos) -> Option<f32> {
        let ambient = w.light_at(at)?;
        let sources = super::lights::camp_light_sources(self, w);
        Some(super::lights::effective_light_fraction(ambient, at, &sources))
    }

    /// LIGHT1: average effective room light quality (0.0..=1.0) incorporating carried lights.
    pub fn room_light_quality(&self, w: &dyn World, room: &super::rooms::Room) -> Option<f32> {
        let sources = super::lights::camp_light_sources(self, w);
        super::lights::room_light_quality_for(room, w, &sources)
    }

    pub fn sync_power(&mut self, grid: &super::power::PowerGrid) {
        self.sync_power_with_rules(grid, &super::rules::Rules::default());
    }

    pub fn sync_power_with_rules(&mut self, grid: &super::power::PowerGrid, rules: &super::rules::Rules) {
        self.sync_power_shared(grid, rules, &std::sync::Arc::new(super::hydroponics::Greenhouse::of(grid, rules)));
    }

    /// As [`Self::sync_power_with_rules`], with the tick's one greenhouse for all settlements.
    pub fn sync_power_shared(&mut self, grid: &super::power::PowerGrid, rules: &super::rules::Rules, green: &std::sync::Arc<super::hydroponics::Greenhouse>) {
        use super::power_machines::ConsumerKind;
        self.rt.powered_lights = grid.powered_consumers(ConsumerKind::ElectricLight);
        self.rt.powered_lights.extend_from_slice(&green.lamps);
        self.rt.greenhouse = green.clone();
        self.rt.powered_freezers = grid.powered_consumers(ConsumerKind::ElectricFreezer);
        self.rt.powered_workshops = grid.powered_consumers(ConsumerKind::ElectricWorkshop);
        self.rt.powered_furnaces = grid.powered_consumers(ConsumerKind::ElectricFurnace);
        // Without a grid nothing feeds a turret.
        let fed = |t: &&super::turrets::Turret| rules.power_enabled && grid.is_powered(t.pos);
        self.rt.defences.powered = self.defences.turrets.iter().filter(fed).map(|t| t.pos).collect();
        let (center, radius) = (self.center, self.radius);
        let at_home = |kind| -> Vec<Pos> {
            let all = grid.powered_consumers(kind);
            all.into_iter().filter(|p| (p[0] - center[0]).abs() <= radius && (p[2] - center[2]).abs() <= radius).collect()
        };
        self.rt.powered_telegraphs = at_home(ConsumerKind::RadioTelegraph);
        self.rt.powered_beacons = at_home(ConsumerKind::TradeBeacon);
        self.rt.power = grid.colony_summary(self.center, self.radius, rules);
        self.rt.power_repairs = grid.repairs_in_range(self.center, self.radius);
        self.rt.worn_converters = grid.worn_converters(self.center, self.radius, rules);
    }

    fn plan_electrician(&self, w: &dyn World, board: &mut Vec<Job>) {
        for &pos in &self.rt.worn_converters {
            if !self.burning_cell(pos) {
                board.push(Job { key: JobKey::RepairPower { pos }, at: pos, urgent: true, detail: Detail::ServiceConverter });
            }
        }
        for rec in &self.rt.power_repairs {
            // A cell something else was built into stays as it is until it is free again.
            let taken = w.block(rec.pos).id().is_some_and(|id| id != super::power::BURNT_CABLE_BLOCK && !super::beauty::is_filth_block(id));
            if self.burning_cell(rec.pos) || taken {
                continue;
            }
            let have = self.stock(w, &rec.block_id) > 0 || self.colonists.iter().any(|c| w.cargo(c.id).contains_key(&rec.block_id));
            if !have {
                continue;
            }
            let clear_burnt = w.block(rec.pos).id() == Some(super::power::BURNT_CABLE_BLOCK);
            board.push(Job {
                key: JobKey::RepairPower { pos: rec.pos },
                at: rec.pos,
                urgent: true,
                detail: Detail::RepairPower { block: rec.block_id.clone(), props: rec.props.clone(), clear_burnt },
            });
        }
    }

    pub fn active_battery_swaps(&self) -> Vec<(u128, super::jobs::BatterySwap)> {
        self.colonists.iter().filter_map(|c| match c.task.as_ref().map(|task| &task.kind) {
            Some(TaskKind::Job(JobKey::BatterySwap { swap })) => Some((c.uuid, *swap)),
            _ => None,
        }).collect()
    }

    fn plan_battery_swaps(&self, w: &dyn World, board: &mut Vec<Job>) {
        for swap in w.battery_swap_candidates(self.center, self.radius) {
            board.push(Job { key: JobKey::BatterySwap { swap }, at: swap.source, urgent: true, detail: Detail::BatterySwap { swap } });
        }
    }

    pub fn workshop_power_bonus(&self, at: Pos, work: Work) -> f32 {
        if !matches!(work, Work::Craft | Work::Smith | Work::Tailor | Work::Cook | Work::Art | Work::Operate) {
            return 1.0;
        }
        let r = super::power_machines::ELECTRIC_WORKSHOP_RADIUS;
        if self.rt.powered_workshops.iter().any(|&p| self.workstation_penalty(p).is_none() && (p[0] - at[0]).abs() <= r && (p[1] - at[1]).abs() <= r && (p[2] - at[2]).abs() <= r) {
            super::power_machines::ELECTRIC_WORKSHOP_SPEED_MULT
        } else {
            1.0
        }
    }

    /// Mood and health refresh.
    pub(crate) fn social(&mut self, w: &dyn World, now: u64) {
        self.settle_stories();
        self.wear_garments(now);
        self.refresh_carried_lights(w);
        let light_sources = super::lights::camp_light_sources(self, w);
        let owner = self.owner;
        let research_mood = super::research_effects::mood_bonus(self);
        let night = w.is_night();
        let size = self.colonists.len();
        let beds = self.colonists.iter().filter(|c| c.bed.is_some()).count();
        self.room_mood_pass(w, now);
        self.note_positions(w);
        self.guilt.retain(|g| g.1 > now);
        let guilt: i32 = self.guilt.iter().map(|g| g.0).sum();
        super::captive_thoughts::refresh_held(self, now);
        let lights_shed = self.rt.power.lights_shed;
        let freezer_shed = self.rt.power.freezer_shed;
        let none = Bonds::default();
        let away: Vec<bool> = (0..size).map(|i| self.colonist_away_on_caravan(i)).collect();
        for (c, away) in self.colonists.iter_mut().zip(away) {
            // Away on a caravan: their mood waits until they are home.
            if away {
                continue;
            }
            c.thoughts.prune(now);
            if c.prisoner.is_none() {
                if lights_shed {
                    c.thoughts.add(&super::thoughts::BROWNOUT_DARKNESS, now, &c.traits);
                }
                if freezer_shed {
                    c.thoughts.add(&super::thoughts::BROWNOUT_FOOD_RISK, now, &c.traits);
                }
            }
            // LIGHT1: awake non-prisoner colonist in darkness (< DARKNESS_THRESHOLD) without carried light gets darkness thought
            // (prisoners have their own cell-lighting mood term in `jail.rs`).
            if !c.asleep && c.prisoner.is_none() {
                if let Some(pos) = w.colonist_pos(c.id) {
                    let at = block_of(pos);
                    if let Some(ambient) = w.light_level(at) {
                        if super::lights::effective_light_level(ambient, at, &light_sources) < super::lights::DARKNESS_THRESHOLD {
                            c.thoughts.add_def(&super::thoughts::IN_DARKNESS, super::thoughts::IN_DARKNESS.raw, now, &c.traits, None);
                        }
                    }
                }
            }
            c.health = w.health(c.id);
            // BP1: the body's share wins once it carries a wound; the entity's own value is what a
            // healthy body (or a game that cannot say) leaves.
            if !c.body.is_unhurt() {
                let max = c.health.map_or(20.0, |(_, m)| m);
                let frac = c.body.health_fraction();
                c.health = Some((frac * max, max));
            }
            // TS1-comfort: a colonist downed by cold or heat counts as badly hurt until it recovers.
            if c.exposure.any() {
                let cons = c.capacities().consciousness.min(1.0);
                let max = c.health.map_or(20.0, |(_, m)| m);
                let own = c.health.map_or(1.0, |(h, m)| if m > 0.0 { h / m } else { 1.0 });
                if cons < own {
                    c.health = Some((cons * max, max));
                }
            }
            let frac = c.health.map_or(1.0, |(h, m)| if m > 0.0 { h / m } else { 1.0 });
            let bonds = if traits::feels_bonds(&c.traits) { &c.bonds } else { &none };
            let cx = traits::MoodCtx {
                night,
                awake: !c.asleep,
                open_sky: w.colonist_pos(c.id).and_then(|p| w.sky_over(block_of(p))),
                has_bed: c.bed.is_some(),
                others_have_beds: beds > usize::from(c.bed.is_some()),
                camp_size: size,
                now,
                memory: &c.memory,
            };
            c.mood = (people::mood(c.hunger, c.rest, frac, bonds, owner) + traits::mood_offset(&c.traits, &cx) + c.room_mood.mood + super::recreation::mood_input(&c.recreation) + guilt + c.mind.mood_effect(now) + c.thoughts.total(now, &c.traits) + super::garments::mood_offset(c.apparel.worn(), w.tainted_worn(c.id).len()) + research_mood + c.tonics.effects(now).mood).clamp(-100, 100);
        }
    }

    // ---------------------------------------------------------------- dispatch

    /// What colonist `i` carries that it keeps no matter the job, and whether `job` goes on with that load
    /// (building goes on with a light load; see [`BUILDER_LOAD`]).
    pub(crate) fn cargo_for(&self, i: usize, w: &dyn World, job: &Job) -> (Counts, bool) {
        let mut cargo = keepable(&w.cargo(self.colonists[i].id), self.colonists[i].hired, self.colonists[i].guards());
        cargo.retain(|k, _| !self.keeps_ranged(i, w, k) && !keeps_profiled_melee(w, k, self.colonists[i].hired, self.colonists[i].guards()));
        self.keep_loadout(i, w, &mut cargo);
        self.keep_ordered_sculptures(w, self.colonists[i].id, &mut cargo);
        let held = cargo.clone();
        // A cable job with no cable to fetch uses no load: it would otherwise stay in the colonist's pack.
        let no_cable = matches!(&job.detail, Detail::Cable { item, .. } if !held.contains_key(item) && self.source(w, item, job.at, &[]).is_none());
        if no_cable || matches!(job.detail, Detail::Clear { .. } | Detail::Place { .. } | Detail::Turn { .. }) {
            cargo = self.surplus(cargo);
        }
        // Building goes on with a light load; see [`BUILDER_LOAD`].
        let light = cargo.values().sum::<u32>() <= BUILDER_LOAD;
        let uses = match &job.detail {
            Detail::Clear { .. } | Detail::Turn { .. } | Detail::BlockOrder { .. } => light,
            Detail::Cable { item, .. } => held.contains_key(item) || (light && !no_cable),
            Detail::Place { item, .. } => {
                // Ground stacks cannot be split. Unload surplus before a trip that
                // would otherwise leave a full stack stranded on the stockpile.
                let needs_space = self.rt.rules.task_queue && light && !cargo.is_empty() && !held.contains_key(item)
                    && super::task_queue::order_of(&job.key).is_some_and(|o| self.rt.build_supply.order_reserved(o, item) == 0)
                    && self.with_ground(w, |stacks| {
                        let room = BUILDER_LOAD.saturating_sub(held.values().sum()).max(1);
                        stacks.iter().filter(|s| s.item == *item && s.count <= FETCH_STACK)
                            .map(|s| s.count).min().is_some_and(|n| n > room)
                    });
                held.contains_key(item) || (light && !needs_space)
            }
            // A stack that still fits the load is picked up on the way instead of storing the load first.
            Detail::Collect { item } => self.rt.rules.task_queue && cargo.len() == 1
                && match (&job.key, cargo.get(item)) {
                    (JobKey::Collect { handle }, Some(held)) => w.items(job.at, 1).iter().any(|l| l.handle == *handle && l.item == *item && held + l.count <= BUILDER_LOAD && (w.cargo_free_slots(self.colonists[i].id) > 0 || held + l.count <= w.max_stack(item))),
                    _ => false,
                },
            Detail::Replant { sapling: item } => cargo.contains_key(item),
            // Farmers and shearers gather what is near in one go before they store it.
            Detail::Harvest | Detail::Till | Detail::Plant { .. } | Detail::Shear => self.keeps_gathering(i, w, job, &cargo),
            Detail::Fish { .. } => super::fishing::carried(&cargo) < super::fishing::MAX_FISHES_IN_INV,
            // Miners and fellers unload once every slot is taken, or sooner with a batch the stockpile is short of.
            Detail::Chop { .. } | Detail::Dig { .. } | Detail::MineSet { .. } => w.cargo_free_slots(self.colonists[i].id) > 0
                && !self.owes_stock(w, cargo.iter().filter(|(item, _)| !super::mine_site::is_supply(item))),
            // FILTH-FL4: scrubbing needs no free hands.
            Detail::Tidy { .. } => true,
            Detail::RepairPower { block, .. } => cargo.contains_key(block),
            _ => false,
        };
        // Storing a harvest keeps what is about to be sown: a seed for each cell to sow or about to be cut, or
        // the job's own potato or carrot.
        if !uses && matches!(job.detail, Detail::Harvest | Detail::Till | Detail::Plant { .. }) {
            let sown = if let Detail::Plant { seed } = &job.detail { Some(seed) } else { None };
            cargo.retain(|item, n| {
                if is_sown_seed(item) {
                    let need = self.rt.board.iter().filter(|j| matches!(&j.detail, Detail::Plant { seed } if seed == item) || j.detail == Detail::Harvest).count();
                    *n = n.saturating_sub(need as u32);
                }
                *n > 0 && sown != Some(item)
            });
        }
        let uses = uses || cargo.is_empty();
        (cargo, uses)
    }

    /// Keep delayed work on the board for carriers, outside the ready window.
    pub(super) fn material_delayed(&self, order: u32, item: &str) -> bool {
        self.rt.rules.task_queue && self.rt.material_wait.get(&order).is_some_and(|items| items.contains_key(item))
    }

    pub(super) fn awaiting_material(&self, id: ColonistId, key: &JobKey, item: &str) -> bool {
        self.rt.rules.task_queue && super::task_queue::order_of(key)
            .and_then(|o| self.rt.material_wait.get(&o)).and_then(|m| m.get(item)).is_some_and(|m| m.contains_key(&id))
    }

    /// Another worker may already have the missing block in hand.
    pub(super) fn defer_shortage(&mut self, i: usize, key: &JobKey, reason: &Reason, now: u64) -> bool {
        let id = self.colonists[i].id;
        // The keep-out bars this colonist, not the job: another may still take it.
        if matches!(reason, Reason::HiveNearby | Reason::OutsideArea) {
            self.rt.hive_wait.entry(id).or_default().insert(key.clone(), now + PLAN_EVERY);
            return true;
        }
        if !self.rt.rules.task_queue { return false; }
        if *reason == Reason::NoPath {
            if self.rt.reach.deferred.remove(&(id, key.clone())) {
                self.rt.dispatch_now = true;
                return true;
            }
            return self.retry_later(id, key);
        }
        let (JobKey::Place { order, .. } | JobKey::Fill { order, .. }, Reason::WaitingFor(item)) = (key, reason) else { return false };
        let workers = self.rt.material_wait.entry(*order).or_default().entry(item.clone()).or_default();
        if workers.is_empty() {
            self.rt.last_plan = None;
            self.rt.dispatch_now = true;
        }
        workers.insert(id, now + PLAN_EVERY * 2);
        true
    }

    /// Ends a rest when work is open to the colonist (#680), once it has walked out of the doorway, pit or
    /// building site it was leaving: a rest is only planned there, so it does not start again where it ends.
    fn stop_resting(&mut self, i: usize, w: &dyn World) -> bool {
        let id = self.colonists[i].id;
        let Some(here) = w.colonist_pos(id).map(block_of) else { return false };
        if self.on_building_site(here) || super::loiter::narrow(w, here) || !self.choose(i, w).is_some_and(|j| still_open(&j, w)) {
            return false;
        }
        self.colonists[i].task = None;
        true
    }

    fn dispatch(&mut self, w: &dyn World, now: u64) {
        self.sync_wardrobe(w);
        let read = super::reach::reader(w);
        let mut probe = super::pathing::Probe::new(&read);
        let mut assigned = 0;
        for i in 0..self.colonists.len() {
            // The cap bounds planner work; a queue holder's next block costs none and is never starved by it.
            if assigned >= ASSIGN_PER_PASS && self.colonists[i].queue.is_empty() {
                if self.colonists[i].task.is_none() && self.rt.queue_stats.contains_key(&self.colonists[i].id) {
                    self.note_bypass(i, super::task_queue::Bypass::AssignCap);
                }
                continue;
            }
            // A rest is free for work (#680); a hurt colonist's retreat is a Loiter too, without the rest's dwell.
            let resting = self.colonists[i].task.as_ref().is_some_and(|t| t.kind == TaskKind::Loiter && t.stages.front().is_some_and(|s| s.dwell == super::loiter::REST_TICKS));
            if (self.colonists[i].task.is_some() && !resting) || w.colonist_pos(self.colonists[i].id).is_none() || self.colonists[i].asleep || self.off_board(i) || self.colonists[i].mind.active.is_some() || self.rt.downed.contains(&self.colonists[i].id) || self.colonists[i].is_child(now) {
                continue;
            }
            self.rt.acting = Some(self.colonists[i].id);
            if resting && !self.stop_resting(i, w) {
                continue;
            }
            self.prime_stores(i, w, now, &mut probe);
            if let Some(DirectOrder::MoveTo(p)) = self.colonists[i].order {
                if super::infest::keeps_out(self, &self.colonists[i], p) {
                    self.colonists[i].order = None;
                    self.colonists[i].status = super::areas::reason(self, &self.colonists[i]).line();
                    continue;
                }
                self.colonists[i].task = Some(Task::new(TaskKind::Order, vec![Stage::new(p, Action::Hold)], vec![], now));
                self.colonists[i].status = line!("status.foundry_settlements.holding", "Holding at %s %s %s", p[0], p[1], p[2]);
                assigned += 1;
                continue;
            }
            let overflow = w.cargo_overflow(self.colonists[i].id);
            if !overflow.is_empty() {
                if let Some(job) = self.choose(i, w).filter(|j| matches!(j.key, JobKey::Rescue { .. } | JobKey::FeedPatient { .. } | JobKey::Treat { .. } | JobKey::Operate { .. })) {
                    if still_open(&job, w) {
                        match self.stage_job(i, &job, w, now) {
                            Ok(task) => {
                                self.rt.claims.insert(job.key.clone(), self.colonists[i].id);
                                self.colonists[i].status = describe(&job);
                                self.colonists[i].task = Some(task);
                                assigned += 1;
                                continue;
                            }
                            // Only the keep-out spares the job: anything else backs it off for all.
                            Err(reason @ (Reason::HiveNearby | Reason::OutsideArea)) => { self.defer_shortage(i, &job.key, &reason, now); }
                            Err(reason) => { self.rt.backoff.insert(job.key, (now + BACKOFF_TICKS, reason)); }
                        }
                    }
                }
                let id = self.colonists[i].id;
                let mut shorter = Vec::new();
                let selection = select_overflow(overflow, |item| {
                    let (to, beat) = self.route_store(w, id, item, &[])?;
                    shorter.extend(beat.then_some(to));
                    Some(to)
                });
                if let Some((to, item, index, identity)) = selection {
                    self.plan_shortcuts(id, shorter.into_iter().filter(|p| *p == to));
                    self.colonists[i].task = Some(Task::new(TaskKind::Deposit, vec![Stage::new(to, Action::PutOverflow { to, item, index, identity })], vec![], now));
                    self.colonists[i].status = line!("status.foundry_settlements.storing_cargo", "Storing cargo");
                    assigned += 1;
                } else {
                    self.colonists[i].status = Reason::NoStorageSpace.line();
                }
                continue;
            }
            if self.start_errand(i, w, now) {
                assigned += usize::from(self.colonists[i].task.is_some());
                continue;
            }
            if self.queue_next(i, w, now) {
                self.queue_fill(i, w);
                continue;
            }
            if self.rt.reach.route_waits(self.colonists[i].id) {
                self.rt.dispatch_now = true;
                continue;
            }
            // #676: nothing left for it but what others hold ahead: it takes one of those.
            if self.rt.rules.task_queue && self.colonists[i].queue.is_empty() && self.choose(i, w).is_none_or(|j| super::task_queue::queueable(&j.key)) {
                let order = self.rt.queue_stats.get(&self.colonists[i].id).and_then(|s| s.order);
                if self.queue_transfer(i, order, w) && self.queue_next(i, w, now) {
                    self.queue_fill(i, w);
                    continue;
                }
            }
            if assigned >= ASSIGN_PER_PASS {
                self.note_bypass(i, super::task_queue::Bypass::AssignCap);
                continue;
            }
            let job = self.choose_reachable(i, w, now, &mut probe);
            if !self.off_hours(i, w) {
                self.note_station_contention(i, job.as_ref(), now);
            }
            let Some(job) = job else {
                // Nothing to do: put away what it carries and a tool in hand its profession doesn't
                // use, so others can have them (armour and its own tools stay with it).
                let id = self.colonists[i].id;
                let hired = self.colonists[i].hired;
                let guard = self.colonists[i].guards();
                let mut cargo = keepable(&w.cargo(id), hired, guard);
                cargo.retain(|k, _| !self.keeps_ranged(i, w, k) && !keeps_profiled_melee(w, k, hired, guard));
                self.keep_loadout(i, w, &mut cargo);
                self.keep_ordered_sculptures(w, id, &mut cargo);
                if self.orders.iter().any(|o| !o.done && o.claimed_by == Some(id)) {
                    cargo = self.surplus(cargo);
                }
                let hand = w.equipment(id).get(&Slot::MainHand).cloned().filter(|h| !keeps(h, hired, guard) && !keeps_profiled_melee(w, h, hired, guard) && !self.keeps_ranged(i, w, h));
                if let Some(h) = &hand {
                    *cargo.entry(h.clone()).or_default() += 1;
                }
                if !cargo.is_empty() {
                    if let Some(mut task) = self.plan_deposit(w, self.colonists[i].id, &cargo, &self.builder_stores(i, w), now) {
                        if hand.is_some() {
                            let here = w.colonist_pos(id).map(block_of).unwrap_or(self.center);
                            task.stages.push_front(Stage::new(here, Action::Unequip { slot: Slot::MainHand }));
                        }
                        self.colonists[i].task = Some(task);
                        self.colonists[i].status = line!("status.foundry_settlements.storing_cargo", "Storing cargo");
                        assigned += 1;
                        continue;
                    }
                }
                if let Some(task) = self.plan_restock(i, w, now).or_else(|| self.plan_loadout_restock(i, w, now)) {
                    self.colonists[i].task = Some(task);
                    self.colonists[i].status = line!("status.foundry_settlements.gearing_up", "Gearing up");
                    assigned += 1;
                    continue;
                }
                // Nothing to do and nothing to put away: play a while.
                if let Some(task) = self.plan_recreation(i, w, now, true) {
                    self.colonists[i].task = Some(task);
                    assigned += 1;
                    continue;
                }
                // Not on a building site, in a pit or in a doorway while it waits.
                if let Some(task) = self.plan_loiter(i, w, now) {
                    self.colonists[i].task = Some(task);
                    assigned += 1;
                    continue;
                }
                self.note_idle(i);
                continue;
            };
            if self.rt.reach.deferred.contains(&(self.colonists[i].id, job.key.clone())) {
                self.rt.dispatch_now = true;
                continue;
            }
            // Carrying things the next job doesn't use: put them away first. Materials the open orders
            // still need stay with a builder.
            let (cargo, uses) = self.cargo_for(i, w, &job);
            if !cargo.is_empty() && !uses {
                // With nowhere to put it, the job goes on with the load still carried.
                if let Some(task) = self.plan_deposit(w, self.colonists[i].id, &cargo, &self.builder_stores(i, w), now) {
                    self.colonists[i].task = Some(task);
                    self.colonists[i].status = line!("status.foundry_settlements.storing_cargo", "Storing cargo");
                    assigned += 1;
                    continue;
                }
            }
            // A tool in hand that others are waiting for and this job doesn't use goes back first.
            let id = self.colonists[i].id;
            if let Some(hand) = w.equipment(id).get(&Slot::MainHand).cloned() {
                let kind = [ToolKind::Pickaxe, ToolKind::Axe, ToolKind::Shovel, ToolKind::Hoe, ToolKind::Shears].into_iter().find(|k| k.matches(&hand));
                let wanted = kind.is_some_and(|k| self.rt.tool_demand.get(&k).is_some_and(|n| *n > 0));
                if wanted && kind != job_tool(&job.detail) && !keeps(&hand, self.colonists[i].hired, self.colonists[i].guards()) {
                    let mut give = Counts::new();
                    give.insert(hand.clone(), 1);
                    if let Some(mut task) = self.plan_deposit(w, id, &give, &[], now) {
                        let here = w.colonist_pos(id).map(block_of).unwrap_or(self.center);
                        task.stages.push_front(Stage::new(here, Action::Unequip { slot: Slot::MainHand }));
                        self.colonists[i].task = Some(task);
                        self.colonists[i].status = line!("status.foundry_settlements.storing_cargo", "Storing cargo");
                        assigned += 1;
                        continue;
                    }
                }
            }
            if !still_open(&job, w) {
                self.rt.board.retain(|j| j.key != job.key);
                continue;
            }
            match self.stage_job(i, &job, w, now) {
                Ok(task) => {
                    for k in std::iter::once(&job.key).chain(task.extra.iter()) {
                        if let JobKey::Courier { item, .. } = k {
                            let n = task.stages.iter().filter_map(|st| match &st.action {
                                Action::Put { item: i, count, .. } if i == item => Some(*count),
                                _ => None,
                            });
                            self.rt.loads.insert(k.clone(), n.sum());
                        }
                    }
                    self.rt.claims.insert(job.key.clone(), self.colonists[i].id);
                    self.claim_order(i, &job.key);
                    for k in &task.extra {
                        self.rt.claims.insert(k.clone(), self.colonists[i].id);
                    }
                    self.colonists[i].status = describe(&job);
                    self.colonists[i].task = Some(task);
                    self.queue_planner_start(i, &job.key);
                    self.queue_fill(i, w);
                    if matches!(&self.colonists[i].order, Some(DirectOrder::Prioritize(k)) if *k == job.key) {
                        self.colonists[i].order = None;
                    }
                    assigned += 1;
                }
                Err(reason) => {
                    self.report_failure(i, Some(&job.key), &reason);
                    if !self.defer_shortage(i, &job.key, &reason, now) {
                        self.rt.backoff.insert(job.key.clone(), (now + BACKOFF_TICKS, reason));
                    }
                }
            }
        }
        self.rt.acting = None;
        // A finished prioritized job (no longer on the board) frees the order.
        let open: std::collections::HashSet<JobKey> = self.rt.board.iter().map(|j| j.key.clone()).collect();
        for c in self.colonists.iter_mut() {
            if matches!(&c.order, Some(DirectOrder::Prioritize(k)) if !open.contains(k)) && c.task.is_none() {
                c.order = None;
            }
        }
    }

    /// What comes before colonist `i`'s next block: gear, bucket, clothes, play. True when one of them has it.
    fn start_errand(&mut self, i: usize, w: &dyn World, now: u64) -> bool {
        // Better armour or a weapon in stock: put it on first.
        if let Some(task) = self.plan_gear(i, w, now).or_else(|| self.plan_bow(i, w, now)) {
            self.colonists[i].task = Some(task);
            self.colonists[i].status = line!("status.foundry_settlements.gearing_up", "Gearing up");
            return true;
        }
        // FIRE-F4: a Firefighter hut's worker carries a bucket.
        if let Some(task) = self.plan_bucket(i, w, now) {
            self.colonists[i].task = Some(task);
            self.colonists[i].status = line!("status.foundry_settlements.gearing_up", "Gearing up");
            return true;
        }
        // Clothes: put on the best the stock has by its outfit policy.
        if let Some(task) = self.plan_outfit(i, w, now) {
            self.colonists[i].task = Some(task);
            self.colonists[i].status = line!("status.foundry_settlements.dressing", "Changing clothes");
            return true;
        }
        if let Some(task) = self.plan_tonic(i, w, now) {
            self.colonists[i].task = Some(task);
            self.colonists[i].status = line!("status.foundry_settlements.fetching_tonic", "Fetching a tonic");
            return true;
        }
        if let Some(task) = self.plan_device(i, w, now) {
            self.colonists[i].task = Some(task);
            self.colonists[i].status = line!("status.foundry_settlements.gearing_up", "Gearing up");
            return true;
        }
        // Low on recreation (or broken down): play first; a colonist that refuses work waits.
        if let Some(task) = self.plan_recreation(i, w, now, false) {
            // Play is long: the queued blocks go back to the others.
            self.queue_release(i);
            self.colonists[i].task = Some(task);
            return true;
        }
        if self.colonists[i].recreation.refuses() {
            // Nobody knows for how long: its blocks go back to the others.
            self.queue_release(i);
            self.colonists[i].status = line!("status.foundry_settlements.breakdown_refuse", "Refusing to work: needs recreation");
            return true;
        }
        false
    }

    /// Whether colonist `r` can carry `patient`: someone else, fit and free, who doctors or hauls.
    pub(crate) fn can_rescue(&self, r: usize, patient: ColonistId) -> bool {
        let c = &self.colonists[r];
        c.id != patient
            && !c.incapable(Work::Doctor)
            && !c.sick
            && c.mind.active.is_none()
            && !self.off_board(r)
            && !self.rt.downed.contains(&c.id)
            && !c.is_child(self.rt.last_tick.unwrap_or(0))
            && (c.task.is_none() || self.response_of(c) == Response::Flee || [Work::Doctor, Work::Haul].into_iter().any(|work| c.hired == Some(work) || c.priorities.get(work).is_some()))
    }

    /// #192: no rescue starts with a hostile this close to the one who is down.
    fn rescue_safe(&self, w: &dyn World, at: Pos) -> bool {
        !self.rt.threats.iter().any(|t| dist2(t.pos, at) <= RESCUE_SAFE * RESCUE_SAFE && !self.sparing(w, t))
    }

    /// A rescue is an emergency (the colony sim's Rescue): it does not wait for a free hand. The nearest
    /// doctor who can drops what they do (or wakes) for it, else the nearest hauler.
    fn send_rescuers(&mut self, w: &mut dyn World, now: u64) {
        let jobs: Vec<Job> = self.rt.board.iter().filter(|j| matches!(j.key, JobKey::Rescue { .. }) && !self.rt.claims.contains_key(&j.key) && !self.rt.backoff.contains_key(&j.key)).cloned().collect();
        for job in jobs {
            let JobKey::Rescue { patient } = job.key else { continue };
            if !self.rescue_safe(&*w, job.at) {
                continue;
            }
            let best = (0..self.colonists.len())
                .filter(|&i| self.can_rescue(i, ColonistId(patient)) && !super::infest::civilian_keep_out(self, &self.colonists[i], &job))
                // Not from a fight, a flight, a player's order, an operation or another rescue.
                .filter(|&i| !matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Order | TaskKind::Flee | TaskKind::Job(JobKey::Defend { .. } | JobKey::Rescue { .. } | JobKey::Operate { .. }))))
                .filter_map(|i| {
                    let c = &self.colonists[i];
                    let here = block_of(w.colonist_pos(c.id)?);
                    let doctor = c.hired == Some(Work::Doctor) || c.priorities.get(Work::Doctor) == Some(1);
                    Some(((!doctor, c.asleep, manhattan(here, job.at)), i))
                })
                .min();
            let Some((_, i)) = best else { continue };
            match self.stage_job(i, &job, &*w, now) {
                Ok(task) => {
                    self.abort(i);
                    if std::mem::take(&mut self.colonists[i].asleep) {
                        let _ = w.sleep(self.colonists[i].id, None);
                    }
                    self.rt.claims.insert(job.key.clone(), self.colonists[i].id);
                    self.colonists[i].status = describe(&job);
                    self.colonists[i].task = Some(task);
                }
                Err(reason) => {
                    self.rt.backoff.insert(job.key.clone(), (now + BACKOFF_TICKS, reason));
                }
            }
        }
    }

    /// The best open job for colonist `i`: its prioritized job, else by priority (its hired profession
    /// counts as 1), urgency, staying on the same kind of work, skill and distance.
    pub fn choose(&self, i: usize, w: &dyn World) -> Option<Job> {
        let c = &self.colonists[i];
        let here = w.colonist_pos(c.id).map(block_of).unwrap_or(self.center);
        let overflow = !w.cargo_overflow(c.id).is_empty();
        let cargo = std::cell::OnceCell::new();
        let open = |j: &&Job| !self.rt.claims.contains_key(&j.key) && !self.rt.backoff.contains_key(&j.key) && !self.rt.reach.blocks(c.id, j.at)
            && !self.retry_later(c.id, &j.key)
            && !c.rules_out(&j.key)
            && !super::infest::civilian_keep_out(self, c, j)
            && !super::infest::lacking(self, c, j, w)
            && !self.clear_occupied_elsewhere(i, w, j)
            && !matches!(&j.detail, Detail::Place { item, .. } if self.awaiting_material(c.id, &j.key, item) && !cargo.get_or_init(|| w.cargo(c.id)).contains_key(item))
            && !matches!(&j.key, JobKey::BatterySwap { swap } if self.rt.claims.keys().any(|key| matches!(key, JobKey::BatterySwap { swap: claimed } if swap.conflicts(*claimed))))
            && (!needs_working_hand(&j.detail) || super::hand_use::check_equip(&c.body, Slot::MainHand, Some("tool"), super::hand_use::threshold(&self.rt.rules)).is_ok())
            && (!overflow || matches!(j.key, JobKey::Rescue { .. } | JobKey::FeedPatient { .. } | JobKey::Treat { .. } | JobKey::Operate { .. }));
        if let Some(DirectOrder::Prioritize(key)) = &c.order {
            if let Some(job) = self.rt.board.iter().filter(open).find(|j| j.key == *key && (!matches!(&j.detail, Detail::Plant { seed } if seed == "foundry_settlements:healing_herb_seeds") || self.permitted(c, j))) {
                return Some(job.clone());
            }
        }
        let off = self.off_hours(i, w);
        let first_bills = std::cell::OnceCell::new();
        // FILTH-FL4: cleaning jobs go place by place; the rank never weighs against other work.
        let place = self.rt.board.iter().filter(open).filter_map(super::chores::tidy_rank).min();
        self.rt
            .board
            .iter()
            .filter(open)
            .filter(|j| !off || self.emergency_job(i, &j.key))
            .filter(|j| !self.queue_excludes(c.id, &j.key))
            .filter(|j| super::chores::tidy_rank(j).is_none_or(|r| Some(r) == place))
            .filter(|j| self.permitted(c, j))
            .filter(|j| self.claim_allows(c, j))
            .filter(|j| !matches!(j.key, JobKey::Bill { bill, .. } if !first_bills.get_or_init(|| self.first_bills(c, |o| open(&o))).values().any(|b| *b == bill)))
            .filter_map(|j| {
                Some((self.job_priority(c, &j.key)?, j))
            })
            .min_by_key(|(p, j)| {
                let work = j.key.work();
                (
                    // A cable job with no cable to fetch holds nothing else up; alone it says what it waits for.
                    matches!(&j.detail, Detail::Cable { item, .. } if !cargo.get_or_init(|| w.cargo(c.id)).contains_key(item) && self.source(w, item, j.at, &[]).is_none()),
                    *p,
                    emergency_rank(&j.key),
                    !j.urgent,
                    !super::animals::jobs::prefers_job(self, c, w, j),
                    std::cmp::Reverse(self.job_rank(j)),
                    c.last_work != Some(work),
                    u32::MAX - c.skill(work),
                    self.rt.rules.task_queue && matches!(&j.detail, Detail::Place { item, .. }
                        if !cargo.get_or_init(|| w.cargo(c.id)).contains_key(item)),
                    manhattan(here, j.at),
                )
            })
            .map(|(_, j)| j.clone())
    }

    /// A tool somebody asked for was made.
    pub(crate) fn tool_made(&mut self, item: &str) {
        let kind = [ToolKind::Pickaxe, ToolKind::Axe, ToolKind::Shovel, ToolKind::Hoe, ToolKind::Shears, ToolKind::Sword].into_iter().find(|k| k.matches(item));
        if let Some(n) = kind.and_then(|k| self.rt.tool_demand.get_mut(&k)) {
            *n = n.saturating_sub(1);
        }
    }

    /// The priority colonist `c` ranks `work` at: hired work counts as 1, a direction may boost it; `None` when off.
    pub(crate) fn effective_priority(&self, c: &Colonist, work: Work) -> Option<u8> {
        let p = c.priorities.get(work)?;
        Some(if c.hired == Some(work) { 1 } else { super::colonist_requests::direction::boost(self, work, p) })
    }

    /// Jobs that need a hire or research.
    pub(super) fn permitted(&self, c: &Colonist, j: &Job) -> bool {
        if c.on_caravan.is_some() && !matches!(j.key, JobKey::PackCaravan { .. }) {
            return false;
        }
        match &j.key {
            // Fighting is for guards or the willing (priority set); patrols only for hired guards.
            JobKey::Plant { .. } => !matches!(&j.detail, Detail::Plant { seed } if seed == "foundry_settlements:healing_herb_seeds" && c.skill(Work::Farm) < 4),
            JobKey::Patrol { .. } => c.hired == Some(Work::Guard),
            JobKey::Defend { target } => self.response_of(c) == Response::Attack && !self.chase_ignored(c.id, *target) && !self.no_way_to(c.id, *target),
            JobKey::Breed { .. } => self.research.has("Husbandry"),
            JobKey::Craft { .. } => self.research.has("Metallurgy"),
            // BN1: the recipe's research, and a smith skilled enough.
            JobKey::Fabricate { .. } => matches!(&j.detail, Detail::Fabricate { item, .. } if super::fabrication::product(item).is_some_and(|d| self.may_fabricate(d).is_ok() && c.skill(Work::Smith) >= d.skill)),
            JobKey::Bill { bill, .. } => self.may_work_bill(c, *bill),
            // A builder fetches for its own order: it doesn't haul to the staging chest first.
            JobKey::Deliver { order, .. } => !self.orders.iter().any(|o| o.id == *order && o.claimed_by == Some(c.id)),
            JobKey::Treat { patient } => *patient != c.id.0,
            JobKey::OperateCorpse { corpse, bill } => self.may_operate_corpse(self.colonists.iter().position(|x| x.id == c.id).unwrap_or(0), *corpse, *bill),
            JobKey::Operate { patient, bill } => self.may_operate(self.colonists.iter().position(|x| x.id == c.id).unwrap_or(0), *patient, *bill),
            JobKey::Rescue { patient } => *patient != c.id.0 && !self.rt.downed.contains(&c.id),
            // Handed out by `send_feeders`.
            JobKey::FeedPatient { .. } => false,
            // The graveyard's burials are its Undertaker's.
            JobKey::Undertake { to, .. } => self.undertakes(c.id, *to),
            // TS4: a part in a Sim's hand is carried by that Sim; picking one up needs a free hand.
            JobKey::ChillPart { from: super::part_spoil::PartSource::Hand(h), .. } => *h == c.id,
            JobKey::ChillPart { from: super::part_spoil::PartSource::Block(_), .. } => c.hand.is_none(),
            JobKey::Tame { .. }
            | JobKey::Train { .. }
            | JobKey::FeedAnimal { .. }
            | JobKey::FillTrough { .. }
            | JobKey::DropFeed { .. }
            | JobKey::Gather { .. }
            | JobKey::Rope { .. }
            | JobKey::Slaughter { .. }
            | JobKey::RescueAnimal { .. }
            | JobKey::Butcher { .. } => super::animals::permitted(self, c, j),
            JobKey::ClearSite { .. } => super::infest::permitted(self, c, j),
            JobKey::PackHaul { .. }
            | JobKey::HiveHarvest { .. }
            | JobKey::Cure { .. }
            | JobKey::RepairGolem { .. }
            | JobKey::BuildGolem { .. } => super::mobs::permitted(self, c, j),
            JobKey::PackCaravan { .. } => super::caravan::permitted(self, c, j),
            _ => true,
        }
    }

    /// Turns a job into stages, reserving the stock it will take.
    pub(crate) fn stage_job(&mut self, i: usize, job: &Job, w: &dyn World, now: u64) -> Result<Task, Reason> {
        let prior = self.rt.acting.replace(self.colonists[i].id);
        self.rt.hive_hid.get_mut().clear();
        let staged = self.stage_job_acting(i, job, w, now);
        self.rt.acting = prior;
        match staged {
            Err(reason) if !self.rt.reach.deferred.contains(&(self.colonists[i].id, job.key.clone())) => Err(super::infest::shortage(self, i, job, reason, now)),
            staged => staged,
        }
    }

    fn stage_job_acting(&mut self, i: usize, job: &Job, w: &dyn World, now: u64) -> Result<Task, Reason> {
        if needs_working_hand(&job.detail) {
            super::hand_use::check_equip(&self.colonists[i].body, Slot::MainHand, Some("tool"), super::hand_use::threshold(&self.rt.rules))?;
        }
        let id = self.colonists[i].id;
        let mut cargo = w.cargo(id);
        let kind = TaskKind::Job(job.key.clone());
        let mut stages = Vec::new();
        let mut reserved = Vec::new();
        let mut extra = Vec::new();
        // Tending chooses from the restocked pack; other jobs claim their own slots first.
        let tends = matches!(job.detail, Detail::Treat { .. });
        if tends {
            self.restock_medicine(i, w, job, &mut cargo, &mut stages, &mut reserved, &[]);
        }
        let job_order_id = match job.key {
            JobKey::Place { order, .. } | JobKey::Fill { order, .. } | JobKey::Deliver { order, .. } => Some(order),
            _ => None,
        };
        match &job.detail {
            Detail::Place { pos, item, block, yaw, stand, props } => {
                let stand = self.stand_spot(w, *pos, *stand, i);
                if !cargo.contains_key(item) {
                    let staging: Vec<Pos> = match job.key {
                        JobKey::Place { order, .. } | JobKey::Fill { order, .. } => self.orders.iter().filter(|o| o.id == order).filter_map(|o| o.staging).collect(),
                        _ => vec![],
                    };
                    // In stock but out of this colonist's reach reads as no path, not as missing.
                    let bounded = self.rt.rules.task_queue && job_order_id.is_some();
                    let mut load = TripLoad::new(w.cargo_free_slots(id));
                    let source = self.source_for_order(w, item, *pos, &staging, job_order_id);
                    if source.is_none() {
                        // A pickup takes the whole stack; what the builder doesn't use is stored when it is idle.
                        let Some(l) = self.ground_for_job(i, w, job, item, *pos, FETCH_STACK.min(load.room(w.max_stack(item)).max(1)), stand, now)? else {
                            if self.stock_for_order(w, item, job_order_id) == 0 {
                                return Err(Reason::WaitingFor(item.clone()));
                            }
                            // A worker who can reach the source or has room for the
                            // whole stack can still do this job.
                            if bounded {
                                self.rt.retry_after.entry(id).or_default().insert(job.key.clone(), now + PLAN_EVERY);
                            }
                            return Err(Reason::NoPath);
                        };
                        stages.push(Stage::new(block_of(l.pos), Action::PickUp { handle: l.handle }));
                    }
                    if let Some((src, n)) = source {
                        let demand = job_order_id.and_then(|o| self.rt.demand.get(&o));
                        // Leave surplus at the source on an existing trip. Don't count
                        // the freed room before the put actually succeeds.
                        if bounded && !cargo.is_empty() && self.rt.stockpiles.contains(&src) {
                            for (extra, count) in self.cargo_for(i, w, job).0 {
                                if self.accepts(src, &extra) && !self.rt.no_room.contains_key(&(src, extra.clone())) {
                                    let mut put = Stage::new(src, Action::Put { to: src, face: Face::Up, item: extra, count });
                                    put.colony_chest = w.is_colony_storage(src);
                                    stages.push(put);
                                }
                            }
                        }
                        // As much as the order still needs, and while there the other materials it will
                        // want: MineColonies' builders carry their building's list, not one handful. While
                        // a deliverer brings them to the staging chest, a handful from the stockpile does.
                        let delivered = staging.iter().any(|s| *s != src && w.container(*s).is_some()) && self.colonists.iter().any(|c| c.id != id && c.priorities.get(Work::Haul).is_some());
                        let crew = job_order_id.filter(|_| bounded).map(|o| self.pickup_crew(i, job, o, w, now)).unwrap_or_default();
                        let need = |k: &str| {
                            let all = if bounded { demand.and_then(|d| d.remaining.get(k)) } else { self.rt.build_wanted.get(k) };
                            let held = cargo.get(k).copied().unwrap_or(0);
                            let total = all.copied().unwrap_or(0).saturating_sub(held);
                            // Top up a partial stack on this trip only as far as the
                            // next load calls for. Otherwise the last log can force a
                            // separate walk even when this chest has all the planks.
                            let load = if bounded {
                                demand.and_then(|d| d.load.get(k)).copied().unwrap_or(0).saturating_sub(held)
                            } else { super::trip_load::FULL };
                            crew.share(k, total).min(load)
                        };
                        // A missing snapshot or a load already at the limit never authorizes
                        // prefetch. Only the one indispensable unit may exceed the soft cap.
                        let batch = if delivered && !bounded { 8 } else { need(item).max(1) };
                        let stack = w.max_stack(item);
                        let n = n.min(batch).min(if delivered { 8 } else { u32::MAX }).min(load.room(stack).max(1));
                        load.take(n, stack);
                        stages.push(self.supply_take_stage(w, src, item.clone(), n));
                        reserved.push((src, item.clone(), n));
                        let mut kinds = 0;
                        let next = if bounded { demand.map_or(&[][..], |d| d.next.as_slice()) } else { &self.rt.build_next };
                        for other in next.iter().filter(|k| !delivered && *k != item && (bounded || !cargo.contains_key(*k))) {
                            if load.is_full() { break; }
                            let available = self.available_for_order(w, src, other, job_order_id);
                            if available == 0 { continue; }
                            let m = load.take(available.min(need(other)), w.max_stack(other));
                            if m == 0 {
                                continue;
                            }
                            stages.push(self.supply_take_stage(w, src, other.clone(), m));
                            reserved.push((src, other.clone(), m));
                            kinds += 1;
                            if kinds == FETCH_KINDS {
                                break;
                            }
                        }
                    }
                }
                stages.push(Stage::timed(stand, Action::Place { pos: *pos, item: item.clone(), block: block.clone(), yaw: *yaw, props: props.clone() }, self.build_dwell(i, false)));
            }
            Detail::Cable { item, block, yaw, props, tool } => {
                if let Some(kind) = tool {
                    self.fetch_tool(i, w, *kind, &cargo, &mut stages, &mut reserved)?;
                }
                self.fetch(w, item, 1, job.at, &cargo, &mut stages, &mut reserved)?;
                let attempt = self.rt.attempts.get(&job.key).copied().unwrap_or(0);
                let stand = self.break_spot(w, job.at, i, attempt);
                let swap = Action::SwapBlock { pos: job.at, item: item.clone(), block: block.clone(), yaw: *yaw, props: props.clone(), tool: *tool };
                stages.push(Stage::timed(stand, swap, self.build_dwell(i, true)));
            }
            Detail::Turn { pos } => {
                let attempt = self.rt.attempts.get(&job.key).copied().unwrap_or(0);
                let stand = self.break_spot(w, *pos, i, attempt);
                stages.push(Stage::timed(stand, Action::Turn { pos: *pos }, self.build_dwell(i, false)));
            }
            Detail::Clear { tool } => {
                if let Some(kind) = tool {
                    self.fetch_tool(i, w, *kind, &cargo, &mut stages, &mut reserved)?;
                }
                let attempt = self.rt.attempts.get(&job.key).copied().unwrap_or(0);
                let stand = self.break_spot(w, job.at, i, attempt);
                stages.push(Stage::timed(stand, Action::Break { pos: job.at, tool: *tool }, self.build_dwell(i, true)));
            }
            Detail::Deliver { item, count, to } => {
                let mut load = self.haul_load(i, w);
                let (src, n) = match self.source_for_order(w, item, *to, &[], job_order_id) {
                    Some((src, n)) => {
                        let n = n.min(*count).min(load.room(w.max_stack(item)).max(1));
                        stages.push(self.supply_take_stage(w, src, item.clone(), n));
                        reserved.push((src, item.clone(), n));
                        (src, n)
                    }
                    None => {
                        let l = self.ground_for_job(i, w, job, item, *to, FETCH_STACK, *to, now)?.ok_or_else(|| Reason::WaitingFor(item.clone()))?;
                        let at = block_of(l.pos);
                        stages.push(Stage::new(at, Action::PickUp { handle: l.handle }));
                        (at, l.count)
                    }
                };
                if n == 0 {
                    return Err(Reason::WaitingFor(item.clone()));
                }
                load.take(n, w.max_stack(item));
                let mut puts = vec![Stage::new(*to, Action::Put { to: *to, face: Face::Up, item: item.clone(), count: n })];
                // Combined hauls: other open deliveries to the same place from the same container.
                let others: Vec<Job> = self
                    .rt
                    .board
                    .iter()
                    .filter(|j| j.key != job.key && !self.rt.claims.contains_key(&j.key) && !self.rt.backoff.contains_key(&j.key))
                    .filter(|j| matches!(&j.detail, Detail::Deliver { to: t, .. } if t == to))
                    .cloned()
                    .collect();
                for other in others {
                    if load.is_full() {
                        break;
                    }
                    let Detail::Deliver { item: oi, count: oc, .. } = &other.detail else { continue };
                    let other_order = match other.key {
                        JobKey::Deliver { order, .. } => Some(order),
                        _ => None,
                    };
                    let avail = self.available_for_order(w, src, oi, other_order).saturating_sub(reserved.iter().filter(|r| r.0 == src && r.1 == *oi).map(|r| r.2).sum());
                    let m = load.take(avail.min(*oc), w.max_stack(oi));
                    if m == 0 {
                        continue;
                    }
                    stages.push(self.supply_take_stage(w, src, oi.clone(), m));
                    reserved.push((src, oi.clone(), m));
                    puts.push(Stage::new(*to, Action::Put { to: *to, face: Face::Up, item: oi.clone(), count: m }));
                    extra.push(other.key.clone());
                }
                stages.extend(puts);
            }
            Detail::Till => {
                self.fetch_tool(i, w, ToolKind::Hoe, &cargo, &mut stages, &mut reserved)?;
                stages.push(Stage::timed(job.at, Action::UseTool { pos: job.at, tool: ToolKind::Hoe }, 6));
            }
            Detail::Plant { seed } => {
                if !cargo.contains_key(seed) {
                    let (src, n) = self.source(w, seed, job.at, &[]).ok_or_else(|| Reason::WaitingFor(seed.clone()))?;
                    // Enough for a few plantings, leaving some for the other farmers.
                    let n = n.min(8);
                    stages.push(self.supply_take_stage(w, src, seed.clone(), n));
                    reserved.push((src, seed.clone(), n));
                }
                stages.push(Stage::timed(job.at, Action::UseOn { pos: job.at, item: seed.clone() }, 4));
            }
            Detail::Harvest => {
                stages.push(Stage::timed(job.at, Action::Harvest { pos: job.at }, 6));
            }
            Detail::CookLoad { raw, fuel } => {
                let station = job.at;
                let (rsrc, rn) = self.source(w, raw, station, &[]).ok_or_else(|| Reason::WaitingFor(raw.clone()))?;
                let spare = self.seed_spare(w, raw);
                if spare == 0 {
                    return Err(Reason::WaitingFor(raw.clone()));
                }
                let rn = rn.min(8).min(spare).min(self.ordered_left(raw).unwrap_or(u32::MAX));
                if rn == 0 {
                    return Err(Reason::Refused("order covered".into()));
                }
                stages.push(self.supply_take_stage(w, rsrc, raw.clone(), rn));
                reserved.push((rsrc, raw.clone(), rn));
                let fuel_inside = w.container(station).is_some_and(|c| c.contains_key(fuel));
                if !fuel_inside {
                    let (fsrc, fnum) = self.source(w, fuel, station, &[]).ok_or_else(|| Reason::WaitingFor(fuel.clone()))?;
                    let fnum = fnum.min(2);
                    stages.push(self.supply_take_stage(w, fsrc, fuel.clone(), fnum));
                    reserved.push((fsrc, fuel.clone(), fnum));
                    stages.push(Stage::new(station, Action::Put { to: station, face: Face::Side, item: fuel.clone(), count: fnum }));
                }
                stages.push(Stage::new(station, Action::Put { to: station, face: Face::Up, item: raw.clone(), count: rn }));
            }
            Detail::CookUnload { output, count } | Detail::SmeltUnload { output, count } => {
                let station = job.at;
                let dest = self.product_store(w, self.colonists[i].id, output, station).ok_or(Reason::NoStorageSpace)?;
                stages.push(Stage::new(station, Action::Take { from: station, face: Face::Down, item: output.clone(), count: *count, plain: false }));
                stages.push(Stage::new(dest, Action::Put { to: dest, face: Face::Up, item: output.clone(), count: *count }));
            }
            _ => self.stage_profession(i, job, w, &cargo, &mut stages, &mut reserved)?,
        }
        if self.rt.rules.task_queue { self.pickup_stages(i, w, job, &mut stages, now)?; }
        self.more_ground(i, w, job, &mut stages, &mut extra);
        if !tends {
            let mut front = Vec::new();
            self.restock_medicine(i, w, job, &mut cargo, &mut front, &mut reserved, &stages);
            // A rescue or a fight cannot wait for a walk to the pantry.
            if !job.urgent {
                self.restock_meals(i, w, job.at, &stages, &mut front, &mut reserved);
            }
            stages.splice(0..0, front);
        }
        let c = &self.colonists[i];
        let barred = if super::areas::anywhere(self, &job.key) { super::infest::hive_barred(self, c, &stages) } else { super::infest::barred(self, c, &stages) };
        if !matches!(job.key, JobKey::Defend { .. }) && barred {
            return Err(super::areas::reason(self, c));
        }
        for (p, item, n) in &reserved {
            if let Some(oid) = job_order_id {
                let at = self.pool(*p);
                self.rt.build_supply.consume(oid, at, item, *n);
            }
            self.reserve(*p, item, *n);
        }
        let mut task = Task::new(kind, stages, reserved, now);
        task.extra = extra;
        task.bench = matches!(job.key, JobKey::Fabricate { .. } | JobKey::Sew { .. } | JobKey::SewOrder { .. }).then_some(job.at)
            .or_else(|| matches!(&job.detail, Detail::Bill { work } if work.beside).then_some(job.at));
        Ok(task)
    }

    /// Adds stages that fetch a tool of `kind` meeting `min_tier` from stock when the colonist lacks one.
    pub(crate) fn fetch_tool_tier(
        &mut self,
        i: usize,
        w: &dyn World,
        kind: ToolKind,
        min_tier: super::ores::ToolTier,
        block: &str,
        cargo: &Counts,
        stages: &mut Vec<Stage>,
        reserved: &mut Vec<(Pos, String, u32)>,
    ) -> Result<(), Reason> {
        super::hand_use::check_equip(&self.colonists[i].body, Slot::MainHand, Some("tool"), super::hand_use::threshold(&self.rt.rules))?;
        let qualifies = |item: &str| kind.matches(item) && super::dig_time::harvests(w, item, block, min_tier);
        let id = self.colonists[i].id;
        let held = w.equipment(id).get(&Slot::MainHand).is_some_and(|h| qualifies(h));
        if held || cargo.keys().any(|k| qualifies(k)) {
            return Ok(());
        }
        let here = w.colonist_pos(id).map(block_of).unwrap_or(self.center);
        let Some((src, tool)) = self.source_where(w, here, |k| qualifies(k)) else {
            *self.rt.tool_demand.entry(kind).or_default() += 1;
            let name = tier_tool_name(kind, min_tier);
            self.hid_any(name, |k| qualifies(k));
            return Err(Reason::NoTool(name.into()));
        };
        stages.push(self.supply_take_stage(w, src, tool.clone(), 1));
        reserved.push((src, tool, 1));
        Ok(())
    }

    /// Adds stages that fetch a tool of `kind` from stock when the colonist has none.
    pub(crate) fn fetch_tool(
        &mut self,
        i: usize,
        w: &dyn World,
        kind: ToolKind,
        cargo: &Counts,
        stages: &mut Vec<Stage>,
        reserved: &mut Vec<(Pos, String, u32)>,
    ) -> Result<(), Reason> {
        super::hand_use::check_equip(&self.colonists[i].body, Slot::MainHand, Some("tool"), super::hand_use::threshold(&self.rt.rules))?;
        let id = self.colonists[i].id;
        let held = w.equipment(id).get(&Slot::MainHand).is_some_and(|h| kind.matches(h));
        if held || cargo.keys().any(|k| kind.matches(k)) {
            return Ok(());
        }
        let here = w.colonist_pos(id).map(block_of).unwrap_or(self.center);
        let Some((src, tool)) = self.source_where(w, here, |k| kind.matches(k)) else {
            *self.rt.tool_demand.entry(kind).or_default() += 1;
            self.hid_any(kind.name(), |k| kind.matches(k));
            return Err(Reason::NoTool(kind.name().into()));
        };
        stages.push(self.supply_take_stage(w, src, tool.clone(), 1));
        reserved.push((src, tool, 1));
        Ok(())
    }

    /// A free standing spot to place a block at `target` from: the planned spot if it's standable and
    /// nobody else stands there, else the nearest standable cell 2-3 blocks away.
    pub(crate) fn stand_spot(&self, w: &dyn World, target: Pos, planned: Pos, i: usize) -> Pos {
        let taken: Vec<Pos> = self
            .colonists
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .filter_map(|(_, c)| c.task.as_ref().and_then(|t| t.stages.back().map(|s| s.at)))
            .collect();
        let standable = |p: Pos| standable(w, p) && !taken.contains(&p) && !self.burning_cell(p);
        if standable(planned) {
            return planned;
        }
        let mut best: Option<(u32, Pos)> = None;
        for dy in [0, -1, 1] {
            for dx in -3i32..=3 {
                for dz in -3i32..=3 {
                    let d = dx.abs().max(dz.abs());
                    // Not on the target, and within reach of it.
                    if d < 2 || dx * dx + dz * dz > 10 {
                        continue;
                    }
                    let p = [target[0] + dx, planned[1] + dy, target[2] + dz];
                    if standable(p) {
                        let score = manhattan(p, planned);
                        if best.is_none_or(|(s, _)| score < s) {
                            best = Some((score, p));
                        }
                    }
                }
            }
        }
        best.map_or(planned, |(_, p)| p)
    }

    /// Food in hand, else from supply; a store lately unwalkable goes last and waits [`BACKOFF_TICKS`].
    pub(crate) fn food_source(&self, i: usize, w: &dyn World, now: u64) -> Option<(Option<Pos>, String)> {
        let id = self.colonists[i].id;
        let hunger = self.colonists[i].hunger;
        // Hunger opens the way out of an allowed area, after everything inside it.
        let starving = hunger < STARVING;
        let here = w.colonist_pos(id).map(block_of).unwrap_or(self.center);
        let packed = w
            .cargo(id)
            .into_keys()
            .filter(|k| super::diet::takes(self, k, hunger))
            .filter_map(|k| super::food::pack_rank(&k).map(|rank| (rank, k)))
            .min();
        let near = self.center;
        let blocked = |p: Pos| self.rt.no_path.contains_key(&(id, p)) || self.rt.reach.blocks(id, p);
        let stock = self
            .food_supply_containers(w)
            .into_iter()
            .flat_map(|p| self.contents(w, p).unwrap_or_default().into_keys().map(move |k| (p, k)))
            .filter(|(p, k)| nutrition(k).is_some() && super::diet::takes(self, k, hunger) && self.available(w, *p, k) > 0 && self.seed_spare(w, k) > 0)
            .filter(|(p, _)| if starving { !super::infest::hive_keeps_out(self, &self.colonists[i], *p) } else { !super::infest::forbids(self, &self.colonists[i], *p) })
            .min_by_key(|(p, k)| (super::areas::outside(self, &self.colonists[i], *p), blocked(*p), !self.is_stock(*p), !self.is_terminal(*p), manhattan(*p, near), u32::MAX - nutrition(k).unwrap_or(0)));
        // The pack is eaten away from the stores; beside one, it is saved.
        let at_home = stock.as_ref().is_some_and(|(p, _)| !blocked(*p) && manhattan(*p, here) <= super::pack_food::HOME_RANGE);
        if let Some((rank, item)) = &packed {
            if *rank < 2 && !at_home {
                return Some((None, item.clone()));
            }
        }
        match stock {
            Some((src, item)) if !(blocked(src) && self.rt.eat_retry.get(&id).is_some_and(|&until| now < until)) => Some((Some(src), item)),
            _ => packed.filter(|(rank, _)| *rank < 2 || hunger < STARVING).map(|(_, item)| (None, item)),
        }
    }

    pub(crate) fn plan_eat(&mut self, i: usize, w: &dyn World, now: u64) -> Option<Task> {
        let (src, item) = self.food_source(i, w, now)?;
        let Some(src) = src else {
            let at = block_of(w.colonist_pos(self.colonists[i].id)?);
            return Some(Task::new(TaskKind::Eat, vec![Stage::new(at, Action::Eat { item })], vec![], now));
        };
        self.reserve(src, &item, 1);
        let task = Task::new(
            TaskKind::Eat,
            vec![
                self.supply_take_stage(w, src, item.clone(), 1),
                Stage::new(src, Action::Eat { item: item.clone() }),
            ],
            vec![(src, item, 1)],
            now,
        );
        if self.colonists[i].hunger < STARVING && !super::infest::hive_barred(self, &self.colonists[i], &task.stages) {
            return Some(task);
        }
        super::infest::hive_free(self, i, task)
    }

    /// MED: sets a colonist's own medicine rule, overriding the camp default.
    pub fn set_medicine_policy(&mut self, id: ColonistId, policy: super::medical_policy::MedicinePolicy) -> bool {
        let Some(i) = self.index(id) else { return false };
        self.colonists[i].medicine_policy = policy;
        self.colonists[i].medicine_follows = false;
        true
    }

    /// MED: makes a colonist follow the camp default of its group.
    pub fn follow_medicine_default(&mut self, id: ColonistId) -> bool {
        let Some(i) = self.index(id) else { return false };
        self.colonists[i].medicine_follows = true;
        true
    }

    /// MED: the rule a doctor uses on `c`.
    pub fn medicine_policy_of(&self, c: &Colonist) -> super::medical_policy::MedicinePolicy {
        use super::medical_policy::MedGroup;
        if !c.medicine_follows {
            return c.medicine_policy;
        }
        self.medicine_default(if c.prisoner.is_some() { MedGroup::Prisoner } else { MedGroup::Colonist })
    }

    pub fn medicine_default(&self, group: super::medical_policy::MedGroup) -> super::medical_policy::MedicinePolicy {
        use super::medical_policy::MedGroup;
        match group {
            MedGroup::Colonist => self.default_colonist_med,
            MedGroup::Prisoner => self.default_prisoner_med,
            MedGroup::Guest => self.default_guest_med,
            MedGroup::Animal => self.default_animal_med,
        }
    }

    /// MED: sets the camp default medicine rule of a group named as in [`MedGroup::parse`].
    ///
    /// [`MedGroup::parse`]: super::medical_policy::MedGroup::parse
    pub fn set_default_medicine_policy(&mut self, group: &str, policy: super::medical_policy::MedicinePolicy) -> bool {
        let Some(group) = super::medical_policy::MedGroup::parse(group) else { return false };
        *self.medicine_default_mut(group) = policy;
        true
    }

    fn medicine_default_mut(&mut self, group: super::medical_policy::MedGroup) -> &mut super::medical_policy::MedicinePolicy {
        use super::medical_policy::MedGroup;
        match group {
            MedGroup::Colonist => &mut self.default_colonist_med,
            MedGroup::Prisoner => &mut self.default_prisoner_med,
            MedGroup::Guest => &mut self.default_guest_med,
            MedGroup::Animal => &mut self.default_animal_med,
        }
    }

    /// MED: one click on a colonist's rule: follow the default, then each own rule in turn.
    pub fn cycle_medicine_rule(&mut self, id: ColonistId, back: bool) -> bool {
        use super::medical_policy::MedicinePolicy;
        let Some(i) = self.index(id) else { return false };
        let c = &self.colonists[i];
        let (first, last) = (MedicinePolicy::ALL[0], MedicinePolicy::ALL[MedicinePolicy::ALL.len() - 1]);
        let next = match (c.medicine_follows, back) {
            (true, false) => Some(first),
            (true, true) => Some(last),
            (false, false) => (c.medicine_policy != last).then(|| c.medicine_policy.next()),
            (false, true) => (c.medicine_policy != first).then(|| c.medicine_policy.prev()),
        };
        match next {
            Some(policy) => self.set_medicine_policy(id, policy),
            None => self.follow_medicine_default(id),
        }
    }

    pub fn cycle_medicine_default(&mut self, group: super::medical_policy::MedGroup, back: bool) {
        let policy = self.medicine_default_mut(group);
        *policy = if back { policy.prev() } else { policy.next() };
    }

    /// Hospital beds, beds of a doctor's hut, and beds inside a hospital room (RC4: a room of a Doctor
    /// building with a bed and no cots): kept for the sick, hospital beds first.
    pub fn hospital_beds(&self) -> Vec<Pos> {
        let rooms: Vec<&super::rooms::Room> = self.rt.rooms.rooms.iter().filter(|r| r.role == super::rooms::Role::Hospital).collect();
        let mut beds: Vec<Pos> = self.rt.beds.iter().copied().filter(|b| self.rt.medical_beds.contains(b) || self.rt.doctor_beds.contains(b) || rooms.iter().any(|r| r.has_bed(*b))).collect();
        beds.sort_by_key(|b| !self.rt.medical_beds.contains(b));
        beds
    }

    /// RC4: what surrounds a treatment of colonist `p` by colonist `i`: +0.1 quality in a hospital bed,
    /// +0.1 with the Medicine research, -0.1 for a downed patient on the ground, x0.7 on oneself. The room's
    /// infection factor is filled in by [`Camp::tend_room_factor`].
    pub(crate) fn tend_ctx(&self, i: usize, p: usize) -> super::body::TendCtx {
        let in_hospital = self.colonists[p].sickbed.is_some_and(|b| self.hospital_beds().contains(&b));
        let on_ground = self.rt.downed.contains(&self.colonists[p].id) && !self.colonists[p].asleep;
        let bed_bonus = if on_ground { -GROUND_PENALTY } else if in_hospital { 0.1 } else { 0.0 } + if self.research.has("Medicine") { 0.1 } else { 0.0 };
        super::body::TendCtx { bed_bonus, self_tend: p == i, room_factor: None }
    }

    /// The cleanliness of the room colonist `p` lies in (None: not loaded; Some(None): outdoors).
    fn tend_room_cleanliness(&self, w: &dyn World, p: usize) -> Option<Option<f32>> {
        let at = block_of(w.colonist_pos(self.colonists[p].id)?);
        // A patient in a bed may read as the cell of the bed or the one above it.
        let room = [at, [at[0], at[1] + 1, at[2]]].iter().find_map(|c| self.rt.rooms.room_at(*c));
        Some(room.map(|r| r.stats.cleanliness))
    }

    /// FILTH-FL3: the infection factor of the room colonist `p` lies in (1.0 outdoors; None: not loaded).
    pub(crate) fn tend_room_factor(&self, w: &dyn World, p: usize) -> Option<f32> {
        let cleanliness = self.tend_room_cleanliness(w, p)?;
        let c = &self.colonists[p];
        let in_hospital_bed = c.asleep && c.sickbed.is_some_and(|b| self.rt.medical_beds.contains(&b));
        let bed = if in_hospital_bed { super::beds::HOSPITAL_BED_INFECTION } else { 1.0 };
        Some(bed * super::surgery::infect_room(cleanliness))
    }

    /// Whether someone well enough doctors (hired as one, or given doctor work).
    pub fn has_doctor(&self) -> bool {
        self.colonists.iter().any(|c| c.prisoner.is_none() && !c.sick && (c.hired == Some(Work::Doctor) || c.priorities.get(Work::Doctor).is_some()))
    }

    /// BP1 seam, C-downed-colonists: a downed colonist neither works nor plans; the others carry them to a
    /// bed (`plan_rescue`). One lying in a bed keeps its sleep task. Returns whether the colonist is down
    /// and must not work or plan this tick.
    pub(crate) fn rescue_downed(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) -> bool {
        if !self.rt.downed.contains(&self.colonists[i].id) {
            return false;
        }
        self.colonists[i].sick = true;
        if self.colonists[i].asleep || matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Sleep)) {
            self.stop_crawl(i, w);
            return false;
        }
        if self.tends_self(i) {
            self.stop_crawl(i, w);
            self.run_stage(i, w, pos, now);
            return true;
        }
        if self.colonists[i].task.is_some() {
            self.abort(i);
        }
        self.crawl_step(i, w, pos, now);
        // Crawled into bed this tick: the sleep task runs from the next.
        if self.colonists[i].task.is_some() {
            return true;
        }
        // "Hungry on the ground: no food" stays while it holds.
        if !self.rt.unfed.contains_key(&self.colonists[i].id) {
            self.colonists[i].status = if self.colonist_crawling(self.colonists[i].id) {
                line!("status.foundry_settlements.crawling", "Crawling")
            } else {
                line!("status.foundry_settlements.downed", "Downed")
            };
        }
        true
    }

    /// A sick colonist's bed: a free hospital bed where the colony has one, else its own.
    pub(crate) fn plan_sickbed(&mut self, i: usize, now: u64) -> Option<Task> {
        let held: Vec<Pos> = self.colonists.iter().enumerate().filter(|(j, _)| *j != i).filter_map(|(_, c)| c.sickbed).collect();
        // FIRE-F4: not one in a burning room.
        let c = &self.colonists[i];
        // A patient keeps the bed it has, whatever its area.
        let kept = |b: Pos| c.sickbed == Some(b) && !super::infest::hive_keeps_out(self, c, b);
        let free = self.hospital_beds().into_iter().find(|b| !held.contains(b) && !self.burning_near(*b) && (kept(*b) || !super::infest::forbids(self, c, *b)));
        let keeps = free.is_some_and(kept);
        match free {
            Some(bed) => {
                self.colonists[i].sickbed = Some(bed);
                let task = Task::new(TaskKind::Sleep, vec![Stage::new(bed, Action::Sleep { bed })], vec![], now);
                if keeps {
                    return Some(task);
                }
                super::infest::hive_free(self, i, task)
            }
            None => {
                self.colonists[i].sickbed = None;
                self.plan_sleep(i, now)
            }
        }
    }

    pub(crate) fn plan_sleep(&mut self, i: usize, now: u64) -> Option<Task> {
        let own = self.colonists[i].bed.filter(|b| self.rt.home_beds.contains(b) && self.rt.beds.contains(b) || self.rt.legacy_bed_claims.contains(b) && self.rt.beds.iter().any(|p| manhattan(*p, *b) <= 1));
        if own.is_none() {
            self.colonists[i].bed = None;
        }
        // An own bed by a hive stays theirs unless a safe one is free.
        let allowed = own.filter(|&b| !super::infest::forbids(self, &self.colonists[i], b));
        // Kept from it by an area only, they borrow another and keep their own; a panic claims none.
        let borrows = self.areas.panic || own.is_some_and(|b| !super::infest::hive_keeps_out(self, &self.colonists[i], b));
        let bed = match allowed {
            Some(b) => b,
            None => {
                // Hospital beds are not anyone's own.
                let mut taken: Vec<Pos> = self.colonists.iter().filter_map(|c| c.bed).collect();
                taken.extend(self.hospital_beds());
                let me = self.colonists[i].id;
                taken.extend(self.colonists.iter().filter(|c| c.id != me).filter_map(super::bed_convert::sleep_bed));
                let holder_of = |p: Pos| self.colonists.iter().find(|c| c.bed == Some(p)).map(|c| c.id);
                let mate_of = |b: Pos| self.rt.bed_mates.iter().find(|(h, _)| *h == b).map(|(_, m)| *m);
                // A double bed's second place goes to a partner only; a partner's bed is sought first.
                let shares = |b: Pos| mate_of(b).and_then(holder_of).is_some_and(|o| super::kinship::relation(&self.kin, me, o) == Some(super::kinship::Relation::Lover));
                let free = self.rt.home_beds.iter().copied().filter(|b| {
                    // An old claim may name the other half of a listed bed.
                    self.rt.beds.contains(b) && !taken.iter().any(|t| t == b || !self.rt.home_beds.contains(t) && manhattan(*t, *b) <= 1)
                        && (mate_of(*b).and_then(holder_of).is_none() || shares(*b))
                        && !super::infest::forbids(self, &self.colonists[i], *b)
                }).min_by_key(|b| !shares(*b))?;
                if !borrows {
                    self.colonists[i].bed = Some(free);
                }
                free
            }
        };
        // FIRE-F4: nobody goes to bed in a burning room.
        if self.burning_near(bed) {
            return None;
        }
        let task = Task::new(TaskKind::Sleep, vec![Stage::new(bed, Action::Sleep { bed })], vec![], now);
        super::infest::hive_free(self, i, task)
    }

    fn keep_ordered_sculptures(&self, w: &dyn World, id: ColonistId, cargo: &mut Counts) {
        for order in &self.studio.orders {
            let item = order.size.block();
            let material = super::sculpture_materials::resolve_or_category(order.material_id.as_deref(), order.material);
            if cargo.contains_key(item) && w.has_material_sculpture(id, item, &material.id) {
                cargo.remove(item);
            }
        }
    }

    /// `cargo` less what the open orders still need of it.
    fn surplus(&self, cargo: Counts) -> Counts {
        cargo.into_iter().filter_map(|(item, n)| {
            let left = n.saturating_sub(self.rt.build_wanted.get(&item).copied().unwrap_or(0));
            (left > 0).then_some((item, left))
        }).collect()
    }

    /// A builder's own places to drop what no stockpile takes: its hut's chest and the staging chests
    /// of open orders (MineColonies' builder dumps into its hut).
    fn builder_stores(&self, i: usize, w: &dyn World) -> Vec<Pos> {
        let c = &self.colonists[i];
        if c.hired != Some(Work::Build) && c.last_work != Some(Work::Build) {
            return Vec::new();
        }
        self.workplaces
            .iter()
            .filter(|p| p.work == Work::Build && c.workplace == Some(p.id))
            .map(|p| p.station)
            .chain(self.orders.iter().filter(|o| !o.done).filter_map(|o| o.staging))
            .filter(|p| w.container(*p).is_some())
            .collect()
    }

    fn plan_deposit(&mut self, w: &dyn World, id: ColonistId, cargo: &Counts, spare: &[Pos], now: u64) -> Option<Task> {
        // TS3: remains only go to a freezer; what has none stays in the colonist's hands.
        let mut shorter = Vec::new();
        let stages: Vec<Stage> = cargo
            .iter()
            .filter_map(|(item, n)| {
                let networked = self.net_store(id, item).filter(|_| w.plain_cargo(id, item) >= *n);
                let here = w.colonist_pos(id).map_or(self.center, block_of);
                let (dest, beat) = match self.mash_barrel(w, item, here).or(networked).map(|t| (t, false)).or_else(|| super::mine_site::unload_into(self, w, id, item).map(|chest| (chest, false))) {
                    Some(place) => place,
                    None => self.route_store(w, id, item, spare)?,
                };
                shorter.extend(beat.then_some(dest));
                Some(Stage::new(dest, Action::Put { to: dest, face: Face::Up, item: item.clone(), count: *n }))
            })
            .collect();
        self.plan_shortcuts(id, shorter);
        if stages.is_empty() {
            return None;
        }
        let i = self.index(id)?;
        super::infest::hive_free(self, i, Task::new(TaskKind::Deposit, stages, vec![], now))
    }

    /// Armour better than what it wears (each slot), and a weapon for guards: take it and put it on.
    fn plan_gear(&mut self, i: usize, w: &dyn World, now: u64) -> Option<Task> {
        let id = self.colonists[i].id;
        let worn = w.equipment(id);
        let cargo = w.cargo(id);
        let here = w.colonist_pos(id).map(block_of).unwrap_or(self.center);
        let mut stages = Vec::new();
        let mut reserved = Vec::new();
        // As with garments: clean beats tainted outright, then the material; the outfit may forbid tainted.
        let allow_tainted = self.colonists[i].outfit.allow_tainted;
        let tainted_worn = w.tainted_worn(id);
        let rank = |clean: bool, item: &str| (clean || allow_tainted).then(|| (clean, w.armour_rank(item)));
        for slot in Slot::ARMOUR {
            // BN2: no boots without a foot to wear them, no leggings without a leg.
            if !super::body_look::can_wear(&self.colonists[i].body, slot) {
                continue;
            }
            // A pumpkin, head or elytra is on by a player's hand: no armour from stock replaces it.
            if worn.get(&slot).is_some_and(|a| Slot::of_curio(a).is_some()) {
                continue;
            }
            let have = worn.get(&slot).map(|a| (!tainted_worn.contains(&slot), w.armour_rank(a)));
            let carried = cargo
                .iter()
                .filter(|(k, _)| Slot::of_armour(k) == Some(slot))
                .filter_map(|(k, n)| Some((rank(*n > w.tainted_cargo(id, k), k)?, k)))
                .max();
            let stored = self.source_ranked(w, here, |p, k| {
                (Slot::of_armour(k) == Some(slot)).then(|| rank(self.available(w, p, k) > w.tainted_in(p, k), k)).flatten()
            });
            // Already carried and nothing better in stock: just put it on.
            if let Some((score, item)) = carried {
                if Some(score) > have && stored.as_ref().is_none_or(|s| s.2 <= score) {
                    stages.push(Stage::new(here, Action::Equip { slot, item: item.clone() }));
                    continue;
                }
            }
            let Some((src, item, score)) = stored else { continue };
            if Some(score) <= have {
                continue;
            }
            stages.push(self.supply_take_stage(w, src, item.clone(), 1));
            stages.push(Stage::new(src, Action::Equip { slot, item: item.clone() }));
            reserved.push((src, item, 1));
        }
        if self.colonists[i].guards() && super::hand_use::check_equip(&self.colonists[i].body, Slot::MainHand, Some("weapon"), super::hand_use::threshold(&self.rt.rules)).is_ok() {
            let held = worn.get(&Slot::MainHand).and_then(|h| melee_rank(w, h));
            let carried = cargo.keys().filter_map(|k| melee_rank(w, k).map(|rank| (rank, k))).max_by_key(|(rank, _)| *rank);
            let stored = self.source_ranked(w, here, |_, k| melee_rank(w, k));
            if let Some((score, item)) = carried {
                if !is_weapon(item) && Some(score) > held && stored.as_ref().is_none_or(|s| s.2 <= score) {
                    stages.push(Stage::new(here, Action::Equip { slot: Slot::MainHand, item: item.clone() }));
                }
            }
            if let Some((src, item, score)) = stored {
                if Some(score) > held.max(carried.map(|(rank, _)| rank)) {
                    stages.push(self.supply_take_stage(w, src, item.clone(), 1));
                    stages.push(Stage::new(src, Action::Equip { slot: Slot::MainHand, item: item.clone() }));
                    reserved.push((src, item, 1));
                }
            }
        }
        if stages.is_empty() {
            return None;
        }
        for (p, item, n) in &reserved {
            self.reserve(*p, item, *n);
        }
        super::infest::hive_free(self, i, Task::new(TaskKind::Gear, stages, reserved, now))
    }

    // ---------------------------------------------------------------- commands and views

    /// Sets a direct order (or clears it with `None`), interrupting the current task. Refused when the
    /// colonist is too upset with the player giving it.
    pub fn command(&mut self, id: ColonistId, order: Option<DirectOrder>) -> bool {
        let Some(i) = self.index(id) else { return false };
        self.abort(i);
        let given = order.is_some();
        self.colonists[i].order = order;
        self.colonists[i].status = idle();
        if given {
            let now = self.rt.last_tick.unwrap_or(0);
            self.note_order(id, now);
        }
        true
    }

    /// Whether a colonist takes direct orders from `player` (refuses when they're rivals).
    pub fn obeys(&self, id: ColonistId, player: u128) -> bool {
        self.index(id).is_some_and(|i| self.colonists[i].bonds.player(player) > -40)
    }

    /// Why a job isn't being worked, if it's backed off.
    pub fn blocked(&self, key: &JobKey) -> Option<&Reason> {
        self.rt.backoff.get(key).map(|(_, r)| r)
    }

    /// One line per pending step of an order: the pinned chain view.
    pub fn order_report(&self, id: u32, w: &dyn World) -> Vec<Line> {
        let Some(order) = self.orders.iter().find(|o| o.id == id) else { return vec![] };
        let total = order.blueprint.parts.len();
        let done = (0..total).filter(|&i| w.block(order.part_pos(i)).id().is_some_and(|id| blueprint::stands(w, order.part_pos(i), id, &order.blueprint.parts[i].block) || self.cable_here(order.part_pos(i), id))).count();
        let head = line!("job.foundry_settlements.order_head", "%s #%s: %s/%s placed%s", &order.blueprint.name, order.id, done, total, if order.done { line!("job.foundry_settlements.order_done", " (done)") } else { Line::lit("") });
        let mut lines = vec![head];
        if order.done {
            return lines;
        }
        let who = order.claimed_by.and_then(|c| self.index(c)).map(|i| self.colonists[i].name.clone());
        lines.push(line!(
            "job.foundry_settlements.order_kind_stage",
            "  %s, stage: %s, priority %s, %s",
            order.kind.title(),
            order.stage.title(),
            order.priority,
            who.map_or_else(|| line!("job.foundry_settlements.order_unclaimed", "waiting for a builder"), |n| line!("job.foundry_settlements.order_builder", "builder %s", n))
        ));
        for job in self.rt.board.iter().filter(|j| match &j.key {
            JobKey::Place { order, .. } | JobKey::Deliver { order, .. } | JobKey::Clear { order, .. } | JobKey::Fill { order, .. } => *order == id,
            _ => false,
        }) {
            let who = self.rt.claims.get(&job.key).and_then(|c| self.index(*c)).map(|i| self.colonists[i].name.clone());
            let state = match (who, self.blocked(&job.key)) {
                (Some(name), _) => line!("job.foundry_settlements.order_working", "%s working", name),
                (None, Some(reason)) => reason.line(),
                (None, None) => line!("job.foundry_settlements.open", "open"),
            };
            lines.push(line!("job.foundry_settlements.order_step", "  %s - %s", describe(job), state));
        }
        lines
    }
}

/// The idle status.
pub fn idle() -> Line {
    line!("status.foundry_settlements.idle", "Idle")
}

/// The block an entity position is in.
/// The box holding both boxes.
pub fn union(a: (Pos, Pos), b: (Pos, Pos)) -> (Pos, Pos) {
    let mut out = a;
    for k in 0..3 {
        out.0[k] = a.0[k].min(b.0[k]);
        out.1[k] = a.1[k].max(b.1[k]);
    }
    out
}

/// Whether two boxes (corners inclusive) share a block.
pub fn overlaps(a: (Pos, Pos), b: (Pos, Pos)) -> bool {
    (0..3).all(|k| a.0[k] <= b.1[k] && b.0[k] <= a.1[k])
}

/// Whether a builder at `pos` places or breaks `block` from there.
pub(crate) fn within_build_range(pos: Vec3, block: Pos) -> bool {
    let (dx, dz) = (pos[0] - (block[0] as f64 + 0.5), pos[2] - (block[2] as f64 + 0.5));
    let dy = block[1] as f64 - pos[1];
    dx * dx + dz * dz <= BUILD_RANGE * BUILD_RANGE && (-BUILD_DOWN..=BUILD_UP).contains(&dy)
}

/// Whether the colonist's body (0.6 wide, 1.95 high) is in `block`'s cell: nothing can be placed there.
pub(super) fn in_cell(pos: Vec3, block: Pos) -> bool {
    let over = |at: f64, cell: i32| at + 0.3 > cell as f64 && at - 0.3 < cell as f64 + 1.0;
    over(pos[0], block[0]) && over(pos[2], block[2]) && pos[1] < block[1] as f64 + 1.0 && pos[1] + 1.95 > block[1] as f64
}

/// A way out of the block no longer than this is left to the builder walking it: about four ticks.
const QUICK_EXIT: f64 = 0.5;

/// How near on each axis the walker counts a cell's middle as reached, so where it may stop.
const ARRIVES: f64 = 0.45;

/// How far a builder at `pos` walks toward `spot` until its body (placing) or its footing (breaking) is out of
/// the way of `action`; `None` when it is not before it stops, `arrives` short of the spot.
fn exit_walk(w: &dyn World, pos: Vec3, spot: Pos, action: &Action, arrives: f64) -> Option<f64> {
    let (block, breaking) = match action {
        Action::Break { pos, .. } => (*pos, true),
        Action::Place { pos, .. } | Action::SwapBlock { pos, .. } => (*pos, false),
        _ => return None,
    };
    let (dx, dz) = (f64::from(spot[0]) + 0.5 - pos[0], f64::from(spot[2]) + 0.5 - pos[2]);
    for k in 1..=40 {
        let t = f64::from(k) / 40.0;
        let q = [pos[0] + dx * t, pos[1], pos[2] + dz * t];
        if if breaking { !supports_worker(w, q, block) } else { !in_cell(q, block) } {
            return Some(t * dx.hypot(dz));
        }
        if (dx * (1.0 - t)).abs() < arrives && (dz * (1.0 - t)).abs() < arrives {
            break;
        }
    }
    None
}

pub(super) fn stands_on(pos: Vec3, block: Pos) -> bool {
    let feet = block_of(pos);
    block == [feet[0], feet[1] - 1, feet[2]]
}

/// A worker can balance on the edge of a block or stand on a partial-height surface.
pub(super) fn supports_worker(w: &dyn World, pos: Vec3, block: Pos) -> bool {
    let height = pos[1] - f64::from(block[1]);
    if !(0.0..=1.501).contains(&height) || [0, 2].iter().any(|&k| (pos[k] - f64::from(block[k]) - 0.5).abs() >= 0.8) {
        return false;
    }
    let top = w.walk_cell(block).and_then(|cell| cell.solid).map(|(_, top)| top);
    // Without collision details, err on the side of keeping any possible support.
    top.is_none_or(|top| height <= top + 0.001)
}

pub fn block_of(p: Vec3) -> Pos {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

/// Swords and axes are weapons.
/// Room for a colonist: two open cells over a floor that does not hurt.
pub(crate) fn standable(w: &dyn World, p: Pos) -> bool {
    // FILTH-FL2: filth has no collision.
    (w.block(p) == BlockView::Air || w.filth_at(p).is_some())
        && w.block([p[0], p[1] + 1, p[2]]) == BlockView::Air
        && w.block([p[0], p[1] - 1, p[2]]).id().is_some_and(|id| !super::hazard(id))
}

pub fn is_weapon(item: &str) -> bool {
    ToolKind::Sword.matches(item) || ToolKind::Axe.matches(item)
}

/// The weapons guards prefer (spears and longswords).
pub const GUARD_WEAPONS: &str = "foundry_settlements:guard_weapons";
/// Ranks a preferred weapon counts above its own: it beats another up to one rank better.
const PREFERRED: u32 = 2;

pub(crate) fn melee_rank(w: &dyn World, item: &str) -> Option<u32> {
    let rank = if is_weapon(item) && item.starts_with("minecraft:") { Some(gear_rank(item)) } else { w.registered_melee_rank(item).or_else(|| is_weapon(item).then(|| gear_rank(item))) };
    rank.map(|r| if w.item_in_tag(item, GUARD_WEAPONS) { r + PREFERRED } else { r })
}

pub(crate) fn keeps_profiled_melee(w: &dyn World, item: &str, hired: Option<Work>, guard: bool) -> bool {
    (guard || hired == Some(Work::Hunt)) && w.registered_melee_rank(item).is_some()
}

pub fn is_combat_weapon(item: &str) -> bool {
    is_weapon(item) || matches!(short(item), "bow" | "crossbow" | "trident" | "mace")
}

pub fn gear_matches(slot: Slot, item: &str) -> bool {
    match slot {
        Slot::Head | Slot::Chest | Slot::Legs | Slot::Feet => Slot::of_worn(item) == Some(slot),
        Slot::MainHand => is_combat_weapon(item),
        Slot::OffHand => false,
    }
}

/// Whether a colonist keeps `item` when idle: armour, combat weapons, and the tools its profession uses.
pub fn keeps(item: &str, hired: Option<Work>, guard: bool) -> bool {
    if guard && is_weapon(item) {
        return true;
    }
    if ToolKind::Sword.matches(item) || matches!(short(item), "bow" | "crossbow" | "trident" | "mace") {
        return true;
    }
    let tool = match hired {
        Some(Work::Mine) => ToolKind::Pickaxe.matches(item) || ToolKind::Shovel.matches(item),
        Some(Work::Lumber) => ToolKind::Axe.matches(item),
        Some(Work::Farm) => ToolKind::Hoe.matches(item),
        Some(Work::Ranch) => ToolKind::Shears.matches(item),
        Some(Work::Fish) => ToolKind::Rod.matches(item),
        Some(Work::Guard | Work::Hunt) => is_weapon(item),
        Some(Work::Firefight) => matches!(item, super::fire_fighting::BUCKET | super::fire_fighting::WATER_BUCKET),
        _ => false,
    };
    tool || Slot::of_armour(item).is_some()
}

/// The tool kind a job works with.
pub(crate) fn job_tool(detail: &Detail) -> Option<ToolKind> {
    match detail {
        Detail::Dig { tool, .. } => Some(*tool),
        Detail::Clear { tool } | Detail::Cable { tool, .. } => *tool,
        Detail::BlockOrder { tool, .. } => *tool,
        Detail::Chop { .. } => Some(ToolKind::Axe),
        Detail::Till => Some(ToolKind::Hoe),
        Detail::Shear => Some(ToolKind::Shears),
        _ => None,
    }
}

fn strip_default() -> bool {
    true
}

fn needs_working_hand(detail: &Detail) -> bool {
    job_tool(detail).is_some() || matches!(detail, Detail::Hunt { .. } | Detail::Defend { .. } | Detail::Fish { .. })
}

/// What an idle colonist puts away: everything it doesn't keep.
fn keepable(cargo: &Counts, hired: Option<Work>, guard: bool) -> Counts {
    cargo.iter().filter(|(k, _)| !keeps(k, hired, guard)).map(|(k, v)| (k.clone(), *v)).collect()
}

/// Whether the world still needs `job` (the board is up to [`PLAN_EVERY`] ticks old).
pub fn still_open(job: &Job, w: &dyn World) -> bool {
    match &job.detail {
        Detail::Place { pos, block, .. } => !w.block(*pos).id().is_some_and(|id| blueprint::stands(w, *pos, id, block)),
        Detail::Cable { block, .. } => !w.block(job.at).id().is_some_and(|id| blueprint::same_block(id, block)),
        Detail::Plant { seed } if super::mobs::guano::is_fertiliser(seed) => super::mobs::guano::growing(w, job.at),
        Detail::Plant { .. } | Detail::Replant { .. } => w.block([job.at[0], job.at[1] + 1, job.at[2]]) == BlockView::Air,
        Detail::Harvest => matches!(w.block(job.at), BlockView::Block { mature: true, .. }),
        Detail::Clear { .. } | Detail::Chop { .. } | Detail::Dig { .. } => matches!(w.block(job.at), BlockView::Block { .. }),
        Detail::BlockOrder { kind, .. } => super::work::block_order_state(kind, w.block(job.at)) == super::work::OrderState::Open,
        Detail::Till => matches!(w.block(job.at).id(), Some("minecraft:dirt" | "minecraft:grass_block")),
        Detail::Tidy { block, .. } => w.block(job.at).id() == Some(block.as_str()),
        Detail::Revive => w.block(job.at).id() == Some(super::corpses::BLOCK),
        Detail::Decorate { .. } | Detail::Furnish { .. } => w.block(job.at) == BlockView::Air,
        // The rubble a miner's own digging leaves is built over.
        Detail::MineSet { .. } => match w.block(job.at) {
            BlockView::Air => true,
            BlockView::Block { id, .. } => super::beauty::is_filth_block(&id),
            BlockView::Unloaded => false,
        },
        Detail::MineHaul { item, .. } => w.container(job.at).is_some_and(|c| c.get(item).is_some_and(|n| *n > 0)),
        Detail::Fish { .. } => w.block_id(job.at).as_deref() == Some("minecraft:water"),
        Detail::RepairPower { block, .. } => w.block(job.at).id() != Some(block.as_str()),
        Detail::ServiceConverter => w.block(job.at).id() == Some(super::rf_converter::RF_CONVERTER_BLOCK),
        _ => true,
    }
}

/// A short description of a job for the roster and order views.
pub fn describe(job: &Job) -> Line {
    let at = super::line::coords;
    match &job.detail {
        Detail::BatterySwap { swap } => line!("job.foundry_settlements.battery_swap", "Swap battery at %s", at(swap.target)),
        Detail::Trade { item, .. } => line!("job.foundry_settlements.trade", "Trade %s", Arg::item(item)),
        Detail::Place { item, pos, .. } if matches!(job.key, JobKey::Fill { .. }) => line!("job.foundry_settlements.fill", "Fill %s", at(*pos)),
        Detail::Place { item, pos, .. } => line!("job.foundry_settlements.place", "Place %s at %s", Arg::item(item), at(*pos)),
        Detail::Clear { .. } => line!("job.foundry_settlements.clear", "Clear %s", at(job.at)),
        Detail::Turn { pos } => line!("job.foundry_settlements.turn", "Turn the block at %s", at(*pos)),
        Detail::Deliver { item, count, .. } => line!("job.foundry_settlements.deliver", "Deliver %s %s", *count, Arg::item(item)),
        Detail::Till => line!("job.foundry_settlements.till", "Till %s", at(job.at)),
        Detail::Plant { seed } if super::mobs::guano::is_fertiliser(seed) => line!("job.foundry_settlements.fertilise", "Fertilise crops with %s", Arg::item(seed)),
        Detail::Plant { seed } => line!("job.foundry_settlements.plant", "Plant %s", Arg::item(seed)),
        Detail::Harvest => line!("job.foundry_settlements.harvest", "Harvest"),
        Detail::CookLoad { raw, .. } => line!("job.foundry_settlements.cook", "Cook %s", Arg::item(raw)),
        Detail::CookUnload { output, .. } => line!("job.foundry_settlements.store", "Store %s", Arg::item(output)),
        Detail::Chop { .. } => line!("job.foundry_settlements.chop", "Fell tree at %s", at(job.at)),
        Detail::Replant { sapling } => line!("job.foundry_settlements.plant", "Plant %s", Arg::item(sapling)),
        Detail::Dig { .. } => line!("job.foundry_settlements.dig", "Dig %s", at(job.at)),
        Detail::MineSet { .. } => line!("job.foundry_settlements.mine_set", "Set up the mine at %s", at(job.at)),
        Detail::MineHaul { item, .. } => line!("job.foundry_settlements.mine_haul", "Carry %s from the mine", Arg::item(item)),
        Detail::BlockOrder { kind: super::jobs::BlockOrderKind::Break { expect }, .. } => line!("job.foundry_settlements.break_order", "Break %s at %s", Arg::item(expect), at(job.at)),
        Detail::BlockOrder { kind: super::jobs::BlockOrderKind::Place { item, .. }, .. } => line!("job.foundry_settlements.place_order", "Place %s at %s", Arg::item(item), at(job.at)),
        Detail::SmeltLoad { ore, .. } => line!("job.foundry_settlements.smelt", "Smelt %s", Arg::item(ore)),
        Detail::SmeltUnload { output, .. } => line!("job.foundry_settlements.store", "Store %s", Arg::item(output)),
        Detail::Prepare { recipe, .. } => line!("job.foundry_settlements.craft", "Craft %s", Arg::item(&recipe.output)),
        Detail::Defend { kind, .. } => line!("job.foundry_settlements.fight", "Fight the %s", super::Arg::entity(kind)),
        Detail::Patrol => line!("job.foundry_settlements.patrol", "Patrol"),
        Detail::Revive => line!("job.foundry_settlements.treat", "Treat a patient"),
        Detail::Treat { .. } => line!("job.foundry_settlements.treat", "Treat a patient"),
        Detail::Operate { .. } => line!("job.foundry_settlements.operate", "Operate on a patient"),
        Detail::OperateCorpse { .. } => line!("job.foundry_settlements.operate_corpse", "Take a part from a body"),
        Detail::Rescue { .. } => line!("job.foundry_settlements.rescue", "Carry a downed colonist to a bed"),
        Detail::FeedPatient { name } => line!("job.foundry_settlements.feed_patient", "Bring a meal to %s", name.clone()),
        Detail::Strip => line!("job.foundry_settlements.strip_corpse", "Strip a corpse"),
        Detail::Bury { grave: true, .. } => line!("job.foundry_settlements.bury", "Bury a corpse"),
        Detail::Bury { grave: false, .. } => line!("job.foundry_settlements.haul_corpse", "Carry a corpse out of the camp"),
        Detail::Study => line!("job.foundry_settlements.study", "Study"),
        Detail::Breed { food, .. } => line!("job.foundry_settlements.breed", "Breed animals with %s", Arg::item(food)),
        Detail::Shear => line!("job.foundry_settlements.shear", "Shear a sheep"),
        Detail::Collect { item } => line!("job.foundry_settlements.collect", "Pick up %s", Arg::item(item)),
        Detail::MachineLoad { item, .. } => line!("job.foundry_settlements.load", "Load %s", Arg::item(item)),
        Detail::MachineUnload { item, .. } => line!("job.foundry_settlements.unload", "Unload %s", Arg::item(item)),
        Detail::CraftStep { item, .. } => line!("job.foundry_settlements.craft", "Craft %s", Arg::item(item)),
        Detail::MachineRun { .. } => line!("job.foundry_settlements.machine_run", "Run a machine at %s", at(job.at)),
        Detail::Hunt { kind } => line!("job.foundry_settlements.hunt", "Hunt the %s", super::Arg::entity(kind)),
        Detail::Tidy { block, .. } if super::beauty::is_filth_block(block) => {
            let name = super::filth::Kind::of_block(block).map_or_else(|| Arg::item(block), |k| k.line().into());
            line!("job.foundry_settlements.clean_filth", "Clean up %s at %s", name, at(job.at))
        }
        Detail::Tidy { block, .. } => line!("job.foundry_settlements.tidy", "Clear %s at %s", Arg::item(block), at(job.at)),
        Detail::Fish { .. } => line!("job.foundry_settlements.fish", "Fish at %s", at(job.at)),
        Detail::Decorate { recipe } => line!("job.foundry_settlements.decorate", "Make a %s for the camp", Arg::item(&recipe.output)),
        Detail::Sculpt { .. } => line!("job.foundry_settlements.sculpt", "Carve a sculpture at %s", at(job.at)),
        Detail::Furnish { item, .. } => line!("job.foundry_settlements.furnish", "Place %s at %s", Arg::item(item), at(job.at)),
        Detail::Refuel { fuel } => line!("job.foundry_settlements.refuel", "Feed the fireplace %s", Arg::item(fuel)),
        Detail::Supply { item, .. } => line!("job.foundry_settlements.supply_ice", "Bring %s to the ice box", Arg::item(item)),
        Detail::Chill { item, .. } => line!("job.foundry_settlements.chill", "Move %s to a freezer", Arg::item(item)),
        Detail::ChillPart { item, .. } => line!("job.foundry_settlements.chill_part", "Carry %s to a freezer", Arg::item(item)),
        Detail::Bill { work } => line!("job.foundry_settlements.craft", "Craft %s", Arg::item(&work.recipe.output)),
        Detail::Fabricate { item, .. } if super::fabrication::product(item).is_some_and(|d| d.dismantles()) => line!("job.foundry_settlements.dismantle", "Dismantle a %s at the fabrication bench", Arg::item(item)),
        Detail::Fabricate { item, .. } => line!("job.foundry_settlements.fabricate", "Make a %s at the fabrication bench", Arg::item(super::fabrication::product(item).map_or(item.as_str(), |d| d.item()))),
        Detail::Tame { .. }
        | Detail::Train { .. }
        | Detail::FeedAnimal { .. }
        | Detail::FillTrough { .. }
        | Detail::DropFeed { .. }
        | Detail::Gather { .. }
        | Detail::Rope { .. }
        | Detail::Slaughter { .. }
        | Detail::RescueAnimal { .. }
        | Detail::Butcher { .. } => super::animals::describe(job),
        Detail::ClearSite { .. } => super::infest::describe(job),
        Detail::PackHaul { .. }
        | Detail::HiveHarvest { .. }
        | Detail::Cure { .. }
        | Detail::RepairGolem { .. }
        | Detail::BuildGolem { .. } => super::mobs::describe(job),
        Detail::PackCaravan { .. } => super::caravan::describe(job),
        Detail::RepairPower { block, .. } => line!("job.foundry_settlements.repair_power", "Repair %s at %s", Arg::item(block), at(job.at)),
        Detail::RearmDefence { .. } | Detail::FireMortar { .. } => super::defences::describe(job),
        Detail::ServiceConverter => line!("job.foundry_settlements.repair_power", "Repair %s at %s", Arg::item(super::rf_converter::RF_CONVERTER_BLOCK), at(job.at)),
        Detail::Cable { block, .. } if block == super::net_cable::CABLE_BLOCK => line!("job.foundry_settlements.lay_cable", "Lay cable at %s", at(job.at)),
        Detail::Cable { block, .. } => line!("job.foundry_settlements.restore_floor", "Put %s back at %s", Arg::item(block), at(job.at)),
    }
}

/// What a missing tool is called: the tier where one matters, else the kind.
pub(crate) fn tier_tool_name(kind: ToolKind, tier: super::ores::ToolTier) -> &'static str {
    if tier == super::ores::ToolTier::Wood { kind.name() } else { tier.label() }
}

/// Encodes a camp for saving.
pub fn encode(camp: &Camp) -> String {
    serde_json::to_string(camp).expect("a camp always serializes")
}

/// Encodes every camp as one JSON list. Typed all the way: a `serde_json::Value` would turn the
/// colonists' u128 UUIDs into floats.
pub fn encode_all(camps: &[Camp]) -> String {
    serde_json::to_string(camps).expect("camps always serialize")
}

/// Decodes a list written by [`encode_all`].
pub fn decode_all(text: &str) -> Result<Vec<Camp>, String> {
    let camps: Vec<Camp> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if let Some(c) = camps.iter().find(|c| c.version > VERSION) {
        return Err(format!("saved by a newer Foundry Settlements (format {})", c.version));
    }
    let mut camps = camps;
    camps.iter_mut().for_each(Camp::migrate_permissions);
    camps.iter_mut().for_each(Camp::migrate_people);
    camps.iter_mut().for_each(|c| c.research.migrate());
    camps.iter_mut().for_each(Camp::migrate_silver);
    Ok(camps)
}

/// Decodes a saved camp. Runtime state starts empty; the next tick rebuilds it from the world.
pub fn decode(text: &str) -> Result<Camp, String> {
    let mut camp: Camp = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if camp.version > VERSION {
        return Err(format!("saved by a newer Foundry Settlements (format {})", camp.version));
    }
    camp.migrate_permissions();
    camp.migrate_people();
    camp.research.migrate();
    camp.migrate_silver();
    Ok(camp)
}

fn select_overflow(overflow: Vec<(String, Option<Vec<u8>>)>, mut destination: impl FnMut(&str) -> Option<Pos>) -> Option<(Pos, String, usize, Vec<u8>)> {
    overflow.into_iter().enumerate().find_map(|(index, (item, identity))| {
        let identity = identity?;
        if super::part_spoil::is_loose_part(&item) { return None; }
        let to = destination(&item)?;
        Some((to, item, index, identity))
    })
}

#[cfg(test)]
mod overflow_selection_tests {
    use super::*;

    #[test]
    fn loose_part_does_not_hide_a_depositable_stack() {
        let part = super::super::body::natural_part_items()[0];
        let stacks = vec![(part.into(), Some(vec![1])), ("minecraft:dirt".into(), Some(vec![2]))];
        let selection = select_overflow(stacks, |_| Some([1, 2, 3]));
        assert_eq!(selection, Some(([1, 2, 3], "minecraft:dirt".into(), 1, vec![2])));
    }

    #[test]
    fn blocked_first_stack_does_not_hide_a_depositable_stack() {
        let stacks = vec![("minecraft:stone".into(), Some(vec![1])), ("minecraft:dirt".into(), Some(vec![2]))];
        let selection = select_overflow(stacks, |item| (item == "minecraft:dirt").then_some([1, 2, 3]));
        assert_eq!(selection, Some(([1, 2, 3], "minecraft:dirt".into(), 1, vec![2])));
    }
}

/// The hidden tie-break among work of the same priority: fire first, then defence, then the rest.
pub(crate) fn emergency_rank(key: &JobKey) -> u8 {
    if super::fire_fighting::is_fire_work(key) {
        0
    } else if matches!(key, JobKey::Defend { .. }) {
        1
    } else {
        2
    }
}
