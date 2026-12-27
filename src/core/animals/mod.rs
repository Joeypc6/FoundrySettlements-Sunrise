//! Animals (specs/ANIMALS.md): the shared types and the dispatch into one file per slice (S0).

pub mod allegiance;
pub mod big_beds;
pub mod bond;
pub mod butcher;
pub mod corpse;
pub mod creeper;
pub mod data;
pub mod gather;
pub mod herd;
pub mod horse;
pub mod hunger;
pub mod jobs;
pub mod knock;
pub mod leading;
pub mod mobrules;
pub mod pens;
pub mod ranch;
pub mod rescue;
pub mod tame;
mod tend;
pub mod train;
pub mod trained;
pub mod ui_animal;
pub mod ui_tab;
pub mod volatile_oil;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod animals_tests;

use super::camp::{Camp, Colonist};
use super::jobs::{Action, Detail, Job, Stage};
use super::timing::Shift;
use super::{Arg, Counts, Creature, Line, Pos, Reason, World};
use crate::line;
use serde::{Deserialize, Serialize};

pub const TAG_TAMED: &str = "foundry.tamed";
pub const TAG_DOWNED: &str = "foundry.downed";
pub const TAG_CORPSE: &str = "foundry.corpse";
pub const ATTACHMENT: &str = "foundry_settlements:animal";
pub const BUTCHER_TABLE: &str = "foundry_settlements:butcher_table";
pub const ANIMAL_BED: &str = "foundry_settlements:animal_bed";
pub const ANIMAL_SLEEPING_SPOT: &str = "foundry_settlements:animal_sleeping_spot";
pub const FEED_TROUGH: &str = "foundry_settlements:feed_trough";
pub const FEEDING_SPOT: &str = "foundry_settlements:feeding_spot";

/// The creature handle of an entity uuid, as `World::creatures` gives it.
pub fn handle_of(uuid: u128) -> u64 {
    (uuid as u64) ^ ((uuid >> 64) as u64)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Owner {
    /// `Camp::colony_id`.
    Colony(u32),
    Player(u128),
}

impl Owner {
    /// Whether this is settlement `colony` or one of its `residents`.
    pub fn is_of(self, colony: u32, residents: &[u128]) -> bool {
        match self {
            Owner::Colony(id) => id == colony,
            Owner::Player(p) => residents.contains(&p),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    #[default]
    Free,
    Follow,
    Stay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MasterRef {
    Colonist(u32),
    Player(u128),
}

/// The trainables, in the order of `AnimalData::training`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Trainable {
    Obedience,
    Release,
    Rescue,
    Haul,
}

impl Trainable {
    pub const ALL: [Trainable; 4] = [Trainable::Obedience, Trainable::Release, Trainable::Rescue, Trainable::Haul];

    pub fn index(self) -> usize {
        match self {
            Trainable::Obedience => 0,
            Trainable::Release => 1,
            Trainable::Rescue => 2,
            Trainable::Haul => 3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Trainable::Obedience => "obedience",
            Trainable::Release => "release",
            Trainable::Rescue => "rescue",
            Trainable::Haul => "haul",
        }
    }

    pub fn parse(s: &str) -> Option<Trainable> {
        Trainable::ALL.into_iter().find(|t| t.name().eq_ignore_ascii_case(s))
    }

    pub fn line(self) -> Line {
        match self {
            Trainable::Obedience => line!("screen.foundry_settlements.animals_train_obedience", "Obedience"),
            Trainable::Release => line!("screen.foundry_settlements.animals_train_release", "Release"),
            Trainable::Rescue => line!("screen.foundry_settlements.animals_train_rescue", "Rescue"),
            Trainable::Haul => line!("screen.foundry_settlements.animals_train_haul", "Haul"),
        }
    }
}

/// A body: when it died, how far it rotted (0..3), the last rot pass, whether it burnt, and its HP/damage state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CorpseState {
    pub died: u64,
    pub rot: f32,
    pub last: u64,
    pub burnt: bool,
    pub hp: f32,
    pub max_hp: f32,
    pub damage_factor: f32,
    pub missing_parts: f32,
    pub mechanical: bool,
    /// It died as one of a frenzied pack: its body rots faster.
    pub frenzied: bool,
}

pub(super) fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn is_none(severity: &f32) -> bool {
    *severity == 0.0
}

/// What an animal's entity attachment holds (spec 0.2).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimalData {
    pub owner: Option<Owner>,
    pub down_until: u64,
    pub corpse: Option<CorpseState>,
    pub next_tame: u64,
    pub food: f32,
    pub malnutrition: f32,
    /// Ash sickness severity, 0..=1.
    #[serde(skip_serializing_if = "is_none")]
    pub ash: f32,
    pub fed_at: u64,
    pub order: Order,
    pub master: Option<MasterRef>,
    pub bonded: Option<MasterRef>,
    pub training: [u8; 4],
    pub train_want: [bool; 4],
    pub next_train: u64,
    pub decay_at: u64,
    pub next_product: Vec<u64>,
    pub breed: u8,
    pub pack_key: u128,
    /// The Enderman's last theft roll (day + 1) and when its loot is gone with it.
    #[serde(skip_serializing_if = "is_zero")]
    pub theft_night: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub loot_until: u64,
    /// Foundry made this mob persistent, so release may undo it.
    pub made_persistent: bool,
    /// The last day (+ 1) a predator rolled to hunt.
    #[serde(skip_serializing_if = "is_zero")]
    pub hunt_day: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<super::health::CreatureBody>,
    /// Its own mod's owner has been taken over once, so a release here stays released (#157).
    pub own_tamed: bool,
    /// Taken over from its own mod and leaves no body: no slaughter order is taken for it (#157).
    pub never_butcher: bool,
    /// How long its settlement had stood still when these clocks were last put right (`SettlementClock::frozen`).
    #[serde(skip_serializing_if = "is_zero")]
    pub frozen_seen: u64,
}

impl AnimalData {
    /// Moves its clocks past the time its settlement stood still since they were last put right; `frozen` is all
    /// of that time so far. An animal that was away for it catches up here, before anything reads its clocks.
    pub fn thaw(&mut self, frozen: u64) {
        self.shift(&Shift(frozen.saturating_sub(self.frozen_seen)));
        self.frozen_seen = frozen;
    }

    pub(super) fn shift(&mut self, s: &Shift) {
        s.all([&mut self.down_until, &mut self.fed_at, &mut self.decay_at, &mut self.next_tame, &mut self.next_train, &mut self.loot_until]);
        s.all(&mut self.next_product);
        s.all(self.corpse.iter_mut().flat_map(|c| [&mut c.died, &mut c.last]));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marks {
    pub tame: bool,
    pub slaughter: bool,
    pub release: bool,
}

/// The colony's row of one animal (`Camp::herd`): the entity wins whenever it is loaded.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HerdAnimal {
    pub uuid: u128,
    pub kind: String,
    pub name: String,
    pub pos: Pos,
    pub marks: Marks,
    /// A pasture zone id.
    pub pen: Option<u32>,
    /// #896: the allowed area it keeps to.
    pub area: Option<u32>,
    pub data: AnimalData,
    /// Age and health as last seen loaded; shown while the animal is away.
    pub baby: Option<bool>,
    pub health: Option<(f32, f32)>,
}

/// A pasture zone's pen settings (`Camp::pens`); empty `kinds` means any penned kind.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pen {
    pub kinds: Vec<String>,
    pub max_adults: u16,
}

/// The live flags of one loaded entity (`engine::animals::table`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub tamed: bool,
    pub downed: bool,
    pub corpse: bool,
    pub baby: bool,
    pub owner: Option<Owner>,
    pub tameable: bool,
    pub downable: bool,
    pub corpse_ok: bool,
    pub calm: bool,
    pub hive: bool,
    pub mad: bool,
    pub loot: bool,
}

/// The animal rules (spec 10) as the camp and the hooks read them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub animals: bool,
    pub downed: bool,
    pub downed_seconds: i32,
    pub death_down_percent: i32,
    pub low_health_down_percent: i32,
    pub corpses: bool,
    pub corpse_cap: i32,
    pub taming: bool,
    pub tame_revenge_percent: i32,
    pub player_tame_skill: i32,
    pub training: bool,
    pub bonding: bool,
    pub tamed_undead_burn: bool,
    pub hunger: bool,
    pub hunger_percent: i32,
    pub creeper_death_explosion: bool,
    pub creeper_death_fire: bool,
    pub creeper_death_block_damage: bool,
    pub creeper_swell_block_damage: bool,
    pub volatile_oil_explodes: bool,
}

impl Settings {
    pub fn of(r: &super::rules::Rules) -> Settings {
        Settings {
            animals: r.animals,
            downed: r.animal_downed,
            downed_seconds: r.animal_downed_seconds,
            death_down_percent: r.animal_death_down_percent,
            low_health_down_percent: r.animal_low_health_down_percent,
            corpses: r.animal_corpses,
            corpse_cap: r.animal_corpse_cap,
            taming: r.taming,
            tame_revenge_percent: r.tame_revenge_percent,
            player_tame_skill: r.player_tame_skill,
            training: r.animal_training,
            bonding: r.animal_bonding,
            tamed_undead_burn: r.tamed_undead_burn,
            hunger: r.animal_hunger,
            hunger_percent: r.animal_hunger_percent,
            creeper_death_explosion: r.creeper_death_explosion,
            creeper_death_fire: r.creeper_death_fire,
            creeper_death_block_damage: r.creeper_death_block_damage,
            creeper_swell_block_damage: r.creeper_swell_block_damage,
            volatile_oil_explodes: r.volatile_oil_explodes,
        }
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings::of(&super::rules::Rules::default())
    }
}

/// A button of an animal page or window (U1, U2).
#[derive(Clone, Debug, PartialEq)]
pub enum AnimalClick {
    ToggleTame { uuid: u128 },
    Train { uuid: u128 },
    Slaughter { uuid: u128 },
    Release { uuid: u128 },
    Forget { uuid: u128 },
    GiveToColony { uuid: u128 },
    SetOrder { uuid: u128, order: Order },
    SetMaster { uuid: u128, master: Option<MasterRef> },
    ToggleTraining { uuid: u128, trainable: Trainable },
    PenKind { zone: u32, kind: String },
    PenMax { zone: u32, up: bool },
}

/// Every animal job of this planning pass (S0 calls each slice's planner).
pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    if !camp.rt.animal_rules.animals {
        return;
    }
    jobs::plan(camp, w, board);
    butcher::plan(camp, w, board);
    hunger::plan(camp, w, board);
    gather::plan(camp, w, board);
    pens::plan(camp, w, board);
    train::plan(camp, w, board);
    rescue::plan(camp, w, board);
}

/// The camp tick's animal passes.
pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    if !camp.rt.animal_rules.animals {
        return;
    }
    herd::tick(camp, w, now);
    pens::tick(camp, w, now);
    train::tick(camp, w, now);
    bond::tick(camp, w, now);
}

/// The stages of an animal job.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(
    camp: &mut Camp,
    i: usize,
    job: &Job,
    w: &dyn World,
    cargo: &Counts,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    match &job.detail {
        Detail::Tame { .. } => jobs::stage(camp, i, job, w, cargo, stages, reserved),
        Detail::Butcher { .. } => butcher::stage(camp, i, job, w, cargo, stages, reserved),
        Detail::FeedAnimal { .. } | Detail::FillTrough { .. } | Detail::DropFeed { .. } => hunger::stage(camp, i, job, w, cargo, stages, reserved),
        Detail::Gather { .. } => gather::stage(camp, i, job, w, cargo, stages, reserved),
        Detail::Rope { .. } | Detail::Slaughter { .. } => pens::stage(camp, i, job, w, cargo, stages, reserved),
        Detail::Train { .. } => train::stage(camp, i, job, w, cargo, stages, reserved),
        Detail::RescueAnimal { .. } => rescue::stage(camp, i, job, w, cargo, stages, reserved),
        _ => Err(Reason::Refused("unknown job".into())),
    }
}

/// The end of an animal stage: `Ok(true)` when it is done.
pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    match action {
        Action::TameAnimal { .. } => jobs::act(camp, i, w, action, now),
        Action::CarryAnimal { .. } | Action::ButcherAnimal { .. } => butcher::act(camp, i, w, action, now),
        Action::FeedAnimal { .. } | Action::StockFeed { .. } => hunger::act(camp, i, w, action, now),
        Action::GatherProduct { .. } => gather::act(camp, i, w, action, now),
        Action::Leash { .. } | Action::Unleash { .. } | Action::SlaughterAnimal { .. } => pens::act(camp, i, w, action, now),
        Action::TrainAnimal { .. } => train::act(camp, i, w, action, now),
        Action::LayAnimal { .. } => rescue::act(camp, i, w, action, now),
        _ => Ok(true),
    }
}

/// The creature an animal stage walks after.
pub fn action_target(action: &Action) -> Option<u64> {
    match action {
        Action::TameAnimal { target, .. }
        | Action::TrainAnimal { target, .. }
        | Action::FeedAnimal { target, .. }
        | Action::GatherProduct { target, .. }
        | Action::Leash { target }
        | Action::SlaughterAnimal { target } => Some(*target),
        _ => None,
    }
}

/// The creature as the last scan saw it, downed, dead and tamed ones included.
pub fn seen(camp: &Camp, handle: u64) -> Option<&Creature> {
    (camp.rt.animals.iter().map(|(_, a)| a))
        .chain(camp.rt.wild.iter())
        .chain(camp.rt.downed_animals.iter())
        .chain(camp.rt.dead_animals.iter())
        .chain(camp.rt.tamed_animals.iter())
        .find(|c| c.handle == handle)
}

/// Whether this colonist may take this animal job.
pub(crate) fn permitted(camp: &Camp, c: &Colonist, job: &Job) -> bool {
    jobs::permitted(camp, c, job)
}

/// The job line of an animal job.
pub(crate) fn describe(job: &Job) -> Line {
    let name = |k: &str| Arg::entity(k);
    match &job.detail {
        Detail::Tame { kind, .. } => line!("job.foundry_settlements.animal_tame", "Tame the %s", name(kind)),
        Detail::Train { kind, .. } => line!("job.foundry_settlements.animal_train", "Train the %s", name(kind)),
        Detail::FeedAnimal { kind, .. } => line!("job.foundry_settlements.animal_feed", "Feed the %s", name(kind)),
        Detail::FillTrough { item, .. } => line!("job.foundry_settlements.animal_fill_trough", "Fill a trough with %s", Arg::item(item)),
        Detail::DropFeed { item, .. } => line!("job.foundry_settlements.animal_drop_feed", "Lay out %s", Arg::item(item)),
        Detail::Gather { kind, .. } => line!("job.foundry_settlements.animal_gather", "Gather from the %s", name(kind)),
        Detail::Rope { kind, .. } => line!("job.foundry_settlements.animal_rope", "Lead the %s to its pen", name(kind)),
        Detail::Slaughter { kind } => line!("job.foundry_settlements.animal_slaughter", "Slaughter the %s", name(kind)),
        Detail::RescueAnimal { kind, .. } => line!("job.foundry_settlements.animal_rescue", "Carry the %s to an animal bed", name(kind)),
        Detail::Butcher { kind, .. } => line!("job.foundry_settlements.animal_butcher", "Butcher the %s", name(kind)),
        _ => Line::lit("?"),
    }
}

/// What a hook saw of an animal while the state was held. A slice may add variants.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Died { uuid: u128, cause: String },
    Left { uuid: u128 },
    Hurt { entity: u32, attacker: i32 },
    Born { child: u128, parents: [u128; 2] },
    Tamed { uuid: u128, player: u128 },
    Clicked { player: u128, uuid: u128 },
}
