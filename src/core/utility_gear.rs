//! GEAR2 (#894): the one combat device a colonist wears: the Ward Belt (its ward is `shield_belt.rs`), the
//! Smoke Satchel, the two rods and the two launchers; who takes which, how they are used and what they do.
//!
//! The camp keeps smoke clouds, dropped devices and frenzied raiders in its save; warm-ups and rockets in flight
//! last seconds and are not saved.

use super::camp::{Camp, Task, TaskKind, block_of};
use super::draft::DraftOrder;
use super::garments::{self, Quality};
use super::jobs::{Action, Stage};
use super::animals::Owner;
use super::event_scope::{self, Target, Weapon};
use super::factions::Status;
use super::line::Line;
use super::prison::Kind;
use super::raids::{self, Member, Phase, Role};
use super::shield_belt::{Outcome, Ward};
use super::{ColonistId, Hit, Pos, Reason, Vec3, Work, World, raid_fate, raid_move, ranged};
use crate::line;
use serde::{Deserialize, Serialize};

pub const SMOKE_RADIUS: f64 = 4.0;
pub const SMOKE_TICKS: u64 = 600;
const SMOKE_CAP: usize = 16;
/// The accuracy left to a colonist who shoots through smoke.
pub const SMOKE_AIM: f64 = 0.3;
/// Percent of the shots through smoke that miss a colonist.
pub const SMOKE_MISS: u64 = 70;
pub const ROD_RANGE: f64 = 20.0;
pub const LAUNCHER_RANGE: f64 = 32.0;
/// A colonist will not fire a rocket at something this close.
pub const LAUNCHER_MIN: f64 = 6.0;
const ROD_WARMUP: u64 = 40;
const LAUNCHER_WARMUP: u64 = 60;
pub const STUN_TICKS: u64 = 2_400;
pub const FRENZY_TICKS: u64 = 1_200;
/// Percent of stuns that burn the target's brain a little.
const BURN_CHANCE: u64 = 12;
const FRENZY_REACH: f64 = 32.0;
/// Blocks a rocket flies in a tick.
const ROCKET_SPEED: f64 = 1.2;
const ROCKETS_CAP: usize = 24;
/// A raid of this many brings a rocketeer, and one more for each further [`ROCKETEER_EVERY`].
pub const ROCKETEER_RAID: u32 = 18;
const ROCKETEER_EVERY: u32 = 20;
const ROCKETEER_RANGE: std::ops::RangeInclusive<f64> = 8.0..=30.0;
/// The warning before a raider's rocket.
pub const ROCKETEER_WARMUP: u64 = 100;
const RECHECK: u64 = 200;
const DROPS_CAP: usize = 64;
const LOOK: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gear {
    WardBelt,
    SmokeSatchel,
    StunRod,
    FrenzyRod,
    TripleLauncher,
    SiegeLauncher,
}

impl Gear {
    pub const ALL: [Gear; 6] = [Gear::WardBelt, Gear::SmokeSatchel, Gear::StunRod, Gear::FrenzyRod, Gear::TripleLauncher, Gear::SiegeLauncher];

    pub fn item(self) -> &'static str {
        match self {
            Gear::WardBelt => "foundry_settlements:ward_belt",
            Gear::SmokeSatchel => "foundry_settlements:smoke_satchel",
            Gear::StunRod => "foundry_settlements:stun_arc_rod",
            Gear::FrenzyRod => "foundry_settlements:frenzy_rod",
            Gear::TripleLauncher => "foundry_settlements:triple_blast_launcher",
            Gear::SiegeLauncher => "foundry_settlements:siege_launcher",
        }
    }

    pub fn of_item(item: &str) -> Option<Gear> {
        Gear::ALL.into_iter().find(|g| g.item() == item)
    }

    pub fn name(self) -> Line {
        match self {
            Gear::WardBelt => line!("item.foundry_settlements.ward_belt", "Ward Belt"),
            Gear::SmokeSatchel => line!("item.foundry_settlements.smoke_satchel", "Smoke Satchel"),
            Gear::StunRod => line!("item.foundry_settlements.stun_arc_rod", "Stun Arc Rod"),
            Gear::FrenzyRod => line!("item.foundry_settlements.frenzy_rod", "Frenzy Rod"),
            Gear::TripleLauncher => line!("item.foundry_settlements.triple_blast_launcher", "Triple Blast Launcher"),
            Gear::SiegeLauncher => line!("item.foundry_settlements.siege_launcher", "Siege Launcher"),
        }
    }

    /// Uses in a new one; the belt is never used up.
    pub fn charges(self) -> Option<u32> {
        match self {
            Gear::WardBelt => None,
            Gear::StunRod | Gear::FrenzyRod => Some(2),
            Gear::SmokeSatchel | Gear::TripleLauncher | Gear::SiegeLauncher => Some(1),
        }
    }

    fn is_rod(self) -> bool {
        matches!(self, Gear::StunRod | Gear::FrenzyRod)
    }

    pub fn is_launcher(self) -> bool {
        matches!(self, Gear::TripleLauncher | Gear::SiegeLauncher)
    }

    /// Whether it does harm, so those incapable of violence refuse it.
    pub fn is_weapon(self) -> bool {
        self.is_rod() || self.is_launcher()
    }
}

/// The device a colonist wears.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Worn {
    pub gear: Gear,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default)]
    pub used: u32,
    #[serde(default)]
    pub ward: Ward,
}

/// Which device a colonist should wear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GearChoice {
    /// Guards take a satchel when they shoot and a belt when they don't; the others nothing.
    #[default]
    Auto,
    Nothing,
    Only(Gear),
}

impl GearChoice {
    pub const ALL: [GearChoice; 8] = [
        GearChoice::Auto,
        GearChoice::Nothing,
        GearChoice::Only(Gear::WardBelt),
        GearChoice::Only(Gear::SmokeSatchel),
        GearChoice::Only(Gear::StunRod),
        GearChoice::Only(Gear::FrenzyRod),
        GearChoice::Only(Gear::TripleLauncher),
        GearChoice::Only(Gear::SiegeLauncher),
    ];

    pub fn is_auto(&self) -> bool {
        *self == GearChoice::Auto
    }

    /// The word of the command.
    pub fn word(self) -> &'static str {
        match self {
            GearChoice::Auto => "auto",
            GearChoice::Nothing => "none",
            GearChoice::Only(gear) => super::short(gear.item()),
        }
    }

    pub fn parse(word: &str) -> Option<GearChoice> {
        GearChoice::ALL.into_iter().find(|c| c.word().eq_ignore_ascii_case(word))
    }

    pub fn name(self) -> Line {
        match self {
            GearChoice::Auto => line!("ui.foundry_settlements.device_auto", "Automatic"),
            GearChoice::Nothing => line!("ui.foundry_settlements.device_nothing", "Nothing"),
            GearChoice::Only(gear) => gear.name(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GearRefusal {
    NotAllowed,
    NoViolence,
    NothingToUse,
    NotDrafted,
    Busy,
    NoTarget,
    NotAPerson,
    OutOfReach,
    TooClose,
    Bystander,
}

impl GearRefusal {
    pub fn line(self) -> Line {
        match self {
            GearRefusal::NotAllowed => line!("message.foundry_settlements.gear_not_allowed", "Your rank may not command the people of this colony."),
            GearRefusal::NoViolence => line!("message.foundry_settlements.gear_no_violence", "Their past makes them incapable of violence: they carry no such weapon."),
            GearRefusal::NothingToUse => line!("message.foundry_settlements.gear_nothing", "They wear no device that can be used."),
            GearRefusal::NotDrafted => line!("message.foundry_settlements.gear_not_drafted", "Draft them first."),
            GearRefusal::Busy => line!("message.foundry_settlements.gear_busy", "They are already using it."),
            GearRefusal::NoTarget => line!("message.foundry_settlements.gear_no_target", "Order them to attack a target first."),
            GearRefusal::NotAPerson => line!("message.foundry_settlements.gear_not_a_person", "The rod only works on the people of a raid."),
            GearRefusal::OutOfReach => line!("message.foundry_settlements.gear_out_of_reach", "The target is too far away or out of sight."),
            GearRefusal::TooClose => line!("message.foundry_settlements.gear_too_close", "The target is too close for a rocket."),
            GearRefusal::Bystander => line!("message.foundry_settlements.gear_bystander", "A player who is no enemy stands too close to the target."),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Smoke {
    pub at: Vec3,
    pub until: u64,
}

/// A device lying where its wearer died, until the world takes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GearDrop {
    pub at: Pos,
    pub gear: Gear,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default)]
    pub used: u32,
}

/// A raider turned on its own.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frenzy {
    pub uuid: u128,
    pub until: u64,
}

/// A raider with a launcher; it fires once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rocketeer {
    pub uuid: u128,
    pub gear: Gear,
    /// Where it fires and when.
    #[serde(default)]
    pub aim: Option<RocketAim>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RocketAim {
    pub to: Vec3,
    pub fire_at: u64,
}

/// The rocketeers of the running raid, kept in `raid_ai::RaidAi`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rocketeers {
    pub raid: Option<u64>,
    pub list: Vec<Rocketeer>,
}

/// A colonist warming up a rod or a launcher.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GearAim {
    pub who: ColonistId,
    pub target: u128,
    pub fire_at: u64,
}

/// Someone in a rocket's blast, or in a raider's sights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Struck {
    Player(u128),
    Colonist(u128),
    Animal(Owner),
    /// One of a faction's people at a site or on a visit.
    Faction(u8),
    /// A villager, a trader or a colonist of nobody.
    Guest,
    /// A raider, a monster or a wild animal.
    Foe,
}

/// A rocket going off: who fired it, for which settlement (`colony_id`), or at it when `hostile`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    pub at: Vec3,
    pub radius: f32,
    pub shooter: u128,
    pub colony: u32,
    pub hostile: bool,
}

/// Whether a rocket of `blast` hurts `who` at `at`: a settlement's by the rule for its other weapons, a raider's
/// only the people and animals of the settlement it raids. Nobody is hurt on another settlement's land.
pub fn rocket_hurts(camps: &[Camp], colony: u32, hostile: bool, who: Struck, at: Pos) -> bool {
    let Some(i) = camps.iter().position(|c| c.colony_id == colony) else { return false };
    if hostile {
        return camps[i].raider_may_aim_at(who) && !camps.iter().enumerate().any(|(k, c)| k != i && super::claims::Claim::of(c).holds(at));
    }
    let target = match who {
        Struck::Foe => Target::Foe,
        Struck::Player(p) | Struck::Animal(Owner::Player(p)) => Target::Player(p),
        Struck::Animal(Owner::Colony(id)) => Target::Settlement(id),
        Struck::Colonist(u) => match camps.iter().find(|c| c.by_uuid(u).is_some()) {
            Some(home) => Target::Settlement(home.colony_id),
            None => return false,
        },
        Struck::Faction(id) if camps[i].factions.list.iter().any(|f| f.id == id && f.status == Status::Hostile) => Target::Foe,
        Struck::Faction(_) | Struck::Guest => return false,
    };
    event_scope::may_target(camps, i, Weapon::Mortar, target, at)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rocket {
    pub at: Vec3,
    pub step: Vec3,
    pub left: u32,
    pub delay: u32,
    pub radius: f32,
    pub shooter: u128,
    /// Fired by a raider: it breaks the colony's buildings.
    pub hostile: bool,
}

/// What the world shows and sounds for a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GearFx {
    Ward,
    WardHit,
    WardBreak,
    SmokeBurst,
    Smoke,
    RodCharge,
    RodFire,
    RocketWarning,
    RocketLaunch,
    RocketTrail,
}

/// What of a camp's devices is not saved.
#[derive(Clone, Debug, Default)]
pub struct GearRt {
    pub checked: std::collections::HashMap<ColonistId, u64>,
    /// Uses asked for in a window, until the tick has a world for them.
    pub asked: Vec<(u128, ColonistId)>,
    pub aims: Vec<GearAim>,
    pub rockets: Vec<Rocket>,
    /// The players this settlement's rockets may hit, kept while one of its people carries a launcher.
    pub enemies: std::collections::BTreeSet<u128>,
    /// What to tell the one player whose order was refused.
    pub answers: Vec<(u128, Line)>,
    /// A device was put on, used up or laid down: the save must follow at once.
    pub changed: bool,
}

fn dist(a: Vec3, b: Vec3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

fn mix(seed: u64) -> u64 {
    let z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (z ^ (z >> 29)).wrapping_mul(0x94D0_49BB_1331_11EB) >> 17
}

/// Whether the line from `a` to `b` touches one of the clouds.
pub fn smoked(clouds: &[Smoke], a: Vec3, b: Vec3) -> bool {
    clouds.iter().any(|c| {
        let d: Vec3 = std::array::from_fn(|k| b[k] - a[k]);
        let len2: f64 = d.iter().map(|v| v * v).sum();
        let along = if len2 > 0.0 { (0..3).map(|k| (c.at[k] - a[k]) * d[k]).sum::<f64>() / len2 } else { 0.0 };
        let near: Vec3 = std::array::from_fn(|k| a[k] + d[k] * along.clamp(0.0, 1.0));
        dist(near, c.at) <= SMOKE_RADIUS
    })
}

/// How far from the target a launcher's rockets may still hurt: a blast reaches twice its radius.
fn danger(gear: Gear) -> f64 {
    let (_, radius, spread) = load(gear);
    f64::from(radius) * 2.0 + spread * std::f64::consts::SQRT_2
}

/// Rockets of a launcher, the radius of each blast and how far apart they land.
fn load(gear: Gear) -> (u32, f32, f64) {
    if gear == Gear::TripleLauncher { (3, 2.0, 1.5) } else { (1, 4.0, 0.0) }
}

/// The rockets one launcher looses from `from` at `to`.
pub fn rockets(gear: Gear, from: Vec3, to: Vec3, shooter: u128, hostile: bool) -> Vec<Rocket> {
    let (count, radius, apart) = load(gear);
    (0..count)
        .map(|k| {
            let spread = [0.0, -apart, apart][k as usize];
            let to = [to[0] + spread, to[1], to[2] - spread];
            let d = dist(from, to).max(0.01);
            Rocket {
                at: from,
                step: std::array::from_fn(|k| (to[k] - from[k]) / d * ROCKET_SPEED),
                left: (d / ROCKET_SPEED).ceil() as u32,
                delay: k * 6,
                radius,
                shooter,
                hostile,
            }
        })
        .collect()
}

impl Camp {
    /// Whether colonist `i`'s ward is up, which also keeps them from shooting out.
    pub(crate) fn warded(&self, i: usize, now: u64) -> bool {
        self.colonists[i].utility.as_ref().is_some_and(|u| u.gear == Gear::WardBelt && u.ward.is_up(u.quality, now))
    }

    pub(crate) fn wears_ward(&self, i: usize) -> bool {
        self.colonists[i].utility.as_ref().is_some_and(|u| u.gear == Gear::WardBelt)
    }

    pub(crate) fn gear_aiming(&self, id: ColonistId) -> bool {
        self.rt.gear.aims.iter().any(|a| a.who == id)
    }

    /// How steady a shot from `from` to `to` is for the smoke between them.
    pub(crate) fn smoke_steady(&self, from: Vec3, to: Vec3) -> f64 {
        if smoked(&self.smoke, from, to) { SMOKE_AIM } else { 1.0 }
    }

    pub fn may_choose_gear(&self, i: usize, choice: GearChoice) -> Result<(), GearRefusal> {
        match choice {
            GearChoice::Only(gear) if gear.is_weapon() && self.colonists[i].incapable_of_violence() => Err(GearRefusal::NoViolence),
            _ => Ok(()),
        }
    }

    pub fn choose_gear(&mut self, id: ColonistId, choice: GearChoice) -> Result<(), GearRefusal> {
        let i = self.index(id).ok_or(GearRefusal::NothingToUse)?;
        self.may_choose_gear(i, choice)?;
        self.colonists[i].gear_choice = choice;
        self.rt.gear.checked.remove(&id);
        Ok(())
    }

    /// The next (or last) device colonist `id` may be told to wear.
    pub(crate) fn cycle_gear(&mut self, id: ColonistId, back: bool) {
        let Some(i) = self.index(id) else { return };
        let all: Vec<GearChoice> = GearChoice::ALL.into_iter().filter(|c| self.may_choose_gear(i, *c).is_ok()).collect();
        let at = all.iter().position(|c| *c == self.colonists[i].gear_choice).unwrap_or(0);
        let next = all[(at + if back { all.len() - 1 } else { 1 }) % all.len()];
        let _ = self.choose_gear(id, next);
    }

    fn wanted_gear(&self, i: usize, w: &dyn World) -> Option<Gear> {
        let c = &self.colonists[i];
        match c.gear_choice {
            GearChoice::Nothing => None,
            GearChoice::Only(gear) => self.may_choose_gear(i, c.gear_choice).is_ok().then_some(gear),
            GearChoice::Auto if !c.guards() => None,
            GearChoice::Auto if ranged::weapon(w, c.id).is_some() || w.stowed_ranged(c.id).is_some() => Some(Gear::SmokeSatchel),
            GearChoice::Auto => Some(Gear::WardBelt),
        }
    }

    /// The trip that fetches the device colonist `i` should wear, or takes off one they should not.
    pub(crate) fn plan_device(&mut self, i: usize, w: &dyn World, now: u64) -> Option<Task> {
        let c = &self.colonists[i];
        let id = c.id;
        if c.prisoner.is_some() || c.leaving.is_some() || c.duty.is_some() || c.is_child(now) {
            return None;
        }
        if c.utility.is_none() && (c.gear_choice == GearChoice::Nothing || c.gear_choice.is_auto() && !c.guards()) {
            return None;
        }
        if self.rt.gear.checked.get(&id).is_some_and(|t| now >= *t && now < t + RECHECK) {
            return None;
        }
        self.rt.gear.checked.insert(id, now);
        let want = self.wanted_gear(i, w);
        let worn = self.colonists[i].utility.as_ref().map(|u| u.gear);
        if worn == want {
            return None;
        }
        let here = w.colonist_pos(id).map(block_of).unwrap_or(self.center);
        if let Some(gear) = want {
            if let Some((from, _)) = self.source(w, gear.item(), here, &[]) {
                let item = gear.item().to_owned();
                self.reserve(from, &item, 1);
                let stages = vec![self.supply_take_stage(w, from, item.clone(), 1), Stage::new(from, Action::WearGear { gear })];
                return super::infest::hive_free(self, i, Task::new(TaskKind::Gear, stages.into_iter().collect(), vec![(from, item, 1)], now));
            }
        }
        let suits = self.colonists[i].gear_choice.is_auto() && want.is_some() && matches!(worn, Some(Gear::WardBelt | Gear::SmokeSatchel));
        if worn.is_none() || suits {
            return None;
        }
        Some(Task::new(TaskKind::Gear, vec![Stage::new(here, Action::ShedGear)], vec![], now))
    }

    /// Colonist `i` puts the carried `gear` on; what they wore goes into their cargo.
    pub(crate) fn do_wear_gear(&mut self, i: usize, w: &mut dyn World, gear: Gear, now: u64) -> Result<bool, Reason> {
        let id = self.colonists[i].id;
        self.do_shed_gear(i, w)?;
        let (quality, used) = w.consume_gear(id, gear.item())?;
        self.colonists[i].utility = Some(Worn { gear, quality, used, ward: Ward::fresh(quality, now) });
        self.rt.gear.changed = true;
        self.rt.gear.checked.remove(&id);
        Ok(true)
    }

    pub(crate) fn do_shed_gear(&mut self, i: usize, w: &mut dyn World) -> Result<bool, Reason> {
        let id = self.colonists[i].id;
        if let Some(worn) = &self.colonists[i].utility {
            w.give_gear(id, worn.gear.item(), worn.quality, worn.used)?;
            self.colonists[i].utility = None;
            self.rt.gear.changed = true;
        }
        Ok(true)
    }

    /// The smith made `output`: a belt gets the quality their skill rolls.
    pub(crate) fn device_crafted(&mut self, i: usize, w: &mut dyn World, output: &str, now: u64) {
        if output != Gear::WardBelt.item() {
            return;
        }
        let c = &self.colonists[i];
        let skill = c.skill(Work::Smith).saturating_sub(1) * 2;
        let quality = garments::craft_quality(skill, mix(now ^ u64::from(c.id.0) << 32));
        if quality == Quality::Normal {
            return;
        }
        match w.replace_garment_quality(c.id, output, quality) {
            Ok(()) => self.masterwork_made(i, quality, now),
            Err(why) => log::warn!("foundry: {}: a new belt kept the normal quality: {why:?}", self.name),
        }
    }

    /// The dead leave their device where they fell.
    pub(crate) fn drop_gear(&mut self, i: usize, at: Pos) {
        let Some(worn) = self.colonists[i].utility.take() else { return };
        self.lay_gear(GearDrop { at, gear: worn.gear, quality: worn.quality, used: worn.used });
    }

    fn lay_gear(&mut self, drop: GearDrop) {
        self.rt.gear.changed = true;
        if self.gear_drops.len() < DROPS_CAP {
            self.gear_drops.push(drop);
        }
    }

    /// Lays down the devices that wait; the camp step cannot, so the server tick end does.
    pub(crate) fn land_gear(&mut self, w: &mut dyn World) {
        if self.gear_drops.is_empty() || !w.can_drop() {
            return;
        }
        let waiting = self.gear_drops.len();
        self.gear_drops.retain(|d| w.spill_gear_item(d.at, d.gear.item(), d.quality, d.used).is_err());
        self.rt.gear.changed |= self.gear_drops.len() < waiting;
    }

    /// Whether colonist `i`'s ward or the smoke kept `hit` off them.
    pub(crate) fn gear_stops(&mut self, i: usize, w: &mut dyn World, hit: &Hit, now: u64) -> bool {
        let id = self.colonists[i].id;
        let pos = w.colonist_pos(id);
        let shot = super::shield::is_projectile(&hit.source);
        if let (true, Some(from), Some(pos)) = (shot, hit.from, pos) {
            let roll = mix(now ^ u64::from(id.0) << 40 ^ u64::from(hit.raw.to_bits()));
            if smoked(&self.smoke, from, pos) && roll % 100 < SMOKE_MISS {
                return true;
            }
        }
        let outcome = match self.colonists[i].utility.as_mut() {
            Some(u) if u.gear == Gear::WardBelt => u.ward.take(u.quality, hit, now),
            Some(u) if u.gear == Gear::SmokeSatchel && shot && pos.is_some_and(|p| !smoked(&self.smoke, p, p)) => {
                self.pop_smoke(i, w, now);
                Outcome::Passed
            }
            _ => Outcome::Passed,
        };
        if let Some(at) = pos {
            match outcome {
                Outcome::Passed => {}
                Outcome::Absorbed => w.gear_fx(GearFx::WardHit, at),
                Outcome::Broke | Outcome::Shorted => w.gear_fx(GearFx::WardBreak, at),
            }
        }
        matches!(outcome, Outcome::Absorbed | Outcome::Broke)
    }

    /// Colonist `i` bursts their satchel where they stand; it is used up.
    fn pop_smoke(&mut self, i: usize, w: &mut dyn World, now: u64) {
        let Some(at) = w.colonist_pos(self.colonists[i].id) else { return };
        self.colonists[i].utility = None;
        self.rt.gear.changed = true;
        if self.smoke.len() >= SMOKE_CAP {
            self.smoke.remove(0);
        }
        self.smoke.push(Smoke { at: [at[0], at[1] + 1.0, at[2]], until: now + SMOKE_TICKS });
        w.gear_fx(GearFx::SmokeBurst, at);
    }

    /// A window's button: the next tick has colonist `id` use their device for `player`, who alone hears a refusal.
    pub(crate) fn ask_gear(&mut self, player: u128, id: ColonistId) {
        if let Err(why) = self.gear_ready(player, id, false) {
            self.rt.gear.answers.push((player, why.line()));
        } else if !self.rt.gear.asked.contains(&(player, id)) {
            self.rt.gear.asked.push((player, id));
        }
    }

    /// Whether `player` may have colonist `id` use their device: which one, and for a weapon its target.
    fn gear_ready(&self, player: u128, id: ColonistId, bypass: bool) -> Result<(usize, Gear, Option<u128>), GearRefusal> {
        if !self.may_draft(player, bypass) {
            return Err(GearRefusal::NotAllowed);
        }
        let i = self.index(id).ok_or(GearRefusal::NothingToUse)?;
        let gear = self.colonists[i].utility.as_ref().map(|u| u.gear).filter(|g| *g != Gear::WardBelt).ok_or(GearRefusal::NothingToUse)?;
        if !self.colonists[i].drafted || !self.can_draft(i) {
            return Err(GearRefusal::NotDrafted);
        }
        if gear == Gear::SmokeSatchel {
            return Ok((i, gear, None));
        }
        if self.gear_aiming(id) {
            return Err(GearRefusal::Busy);
        }
        let Some(DraftOrder::Attack { uuid, .. }) = self.colonists[i].draft_order else { return Err(GearRefusal::NoTarget) };
        Ok((i, gear, Some(uuid)))
    }

    /// `player` has colonist `id` use the device they wear, a rod or launcher on the target of their attack order.
    pub fn use_gear(&mut self, w: &mut dyn World, player: u128, id: ColonistId, bypass: bool, now: u64) -> Result<(), GearRefusal> {
        let (i, gear, target) = self.gear_ready(player, id, bypass)?;
        let Some(uuid) = target else {
            self.pop_smoke(i, w, now);
            return Ok(());
        };
        self.gear_line(w, i, gear, uuid)?;
        self.rt.gear.aims.push(GearAim { who: id, target: uuid, fire_at: now + if gear.is_rod() { ROD_WARMUP } else { LAUNCHER_WARMUP } });
        self.cancel_draw(self.colonists[i].uuid);
        if gear.is_launcher() {
            if let Some(at) = w.colonist_pos(id) {
                w.gear_fx(GearFx::RocketWarning, at);
            }
        }
        Ok(())
    }

    /// Where colonist `i`'s device would strike `target` from and at.
    fn gear_line(&self, w: &dyn World, i: usize, gear: Gear, target: u128) -> Result<(Vec3, Vec3), GearRefusal> {
        let id = self.colonists[i].id;
        let foe = w.raider_creature(target).filter(|_| w.raider_health(target).is_none_or(|(health, _)| health > 0.0)).ok_or(GearRefusal::NoTarget)?;
        if gear.is_rod() && (raid_kind(self, target).is_none() || self.raid_ai.fates.is_down(target)) {
            return Err(GearRefusal::NotAPerson);
        }
        let from = w.colonist_pos(id).ok_or(GearRefusal::OutOfReach)?;
        let reach = if gear.is_rod() { ROD_RANGE } else { LAUNCHER_RANGE };
        if dist(from, foe.pos) > reach || !w.sees(id, foe.handle) {
            return Err(GearRefusal::OutOfReach);
        }
        if gear.is_launcher() && dist(from, foe.pos) < LAUNCHER_MIN {
            return Err(GearRefusal::TooClose);
        }
        if gear.is_launcher() && w.players_around(foe.pos, danger(gear)).iter().any(|p| !self.rt.gear.enemies.contains(p)) {
            return Err(GearRefusal::Bystander);
        }
        Ok(([from[0], from[1] + 1.5, from[2]], [foe.pos[0], foe.pos[1] + 0.8, foe.pos[2]]))
    }

    fn fire_aims(&mut self, w: &mut dyn World, now: u64) {
        for aim in std::mem::take(&mut self.rt.gear.aims) {
            let Some(i) = self.index(aim.who).filter(|&i| self.colonists[i].drafted && self.can_draft(i)) else { continue };
            let Some(gear) = self.colonists[i].utility.as_ref().map(|u| u.gear).filter(|g| g.is_weapon()) else { continue };
            let Ok((from, to)) = self.gear_line(w, i, gear, aim.target) else { continue };
            w.gesture(aim.who, to, false);
            if now < aim.fire_at {
                if now % 5 == 0 {
                    w.gear_fx(if gear.is_rod() { GearFx::RodCharge } else { GearFx::RocketTrail }, from);
                }
                self.rt.gear.aims.push(aim);
                continue;
            }
            self.spend_charge(i);
            match gear {
                Gear::StunRod => {
                    w.gear_fx(GearFx::RodFire, to);
                    raid_fate::stun(self, w, aim.target, now);
                    if mix(now ^ raid_fate::handle(aim.target)) % 100 < BURN_CHANCE {
                        w.raider_brain_burn(aim.target);
                    }
                }
                Gear::FrenzyRod => {
                    w.gear_fx(GearFx::RodFire, to);
                    self.raid_ai.frenzied.retain(|f| f.uuid != aim.target);
                    self.raid_ai.frenzied.push(Frenzy { uuid: aim.target, until: now + FRENZY_TICKS });
                }
                _ => self.launch(w, gear, from, to, self.colonists[i].uuid, false),
            }
        }
    }

    fn spend_charge(&mut self, i: usize) {
        let slot = &mut self.colonists[i].utility;
        let Some(worn) = slot else { return };
        worn.used += 1;
        self.rt.gear.changed = true;
        if worn.gear.charges().is_some_and(|n| worn.used >= n) {
            *slot = None;
        }
    }

    fn launch(&mut self, w: &mut dyn World, gear: Gear, from: Vec3, to: Vec3, shooter: u128, hostile: bool) {
        w.gear_fx(GearFx::RocketLaunch, from);
        let room = ROCKETS_CAP.saturating_sub(self.rt.gear.rockets.len());
        self.rt.gear.rockets.extend(rockets(gear, from, to, shooter, hostile).into_iter().take(room));
    }

    fn fly_rockets(&mut self, w: &mut dyn World) {
        for mut r in std::mem::take(&mut self.rt.gear.rockets) {
            if r.delay > 0 {
                r.delay -= 1;
                self.rt.gear.rockets.push(r);
                continue;
            }
            let next: Vec3 = std::array::from_fn(|k| r.at[k] + r.step[k]);
            let ahead: Vec3 = std::array::from_fn(|k| r.at[k] + r.step[k] * 1.5);
            let open = raid_move::clear_ray(w, r.at, ahead);
            if open && r.left > 0 {
                r.at = next;
                r.left -= 1;
                w.gear_fx(GearFx::RocketTrail, r.at);
                self.rt.gear.rockets.push(r);
                continue;
            }
            w.rocket_burst(Blast { at: r.at, radius: r.radius, shooter: r.shooter, colony: self.colony_id, hostile: r.hostile });
            if r.hostile {
                let hit = block_of(if open { r.at } else { next });
                let reach = (r.radius / 2.0).ceil() as i32;
                let cells = (-reach..=reach).flat_map(|x| (-reach..=reach).flat_map(move |y| (-reach..=reach).map(move |z| [x, y, z])));
                self.blast_buildings(w, hit, cells.filter(|c| c.iter().map(|v| v * v).sum::<i32>() <= reach * reach));
            }
        }
    }

    fn run_frenzied(&mut self, w: &mut dyn World, now: u64) {
        for f in std::mem::take(&mut self.raid_ai.frenzied) {
            let over = now >= f.until || raid_kind(self, f.uuid).is_none() || self.raid_ai.fates.is_down(f.uuid);
            if over {
                w.raider_turn_on(f.uuid, false, None);
                continue;
            }
            let foe = w.raider_pos(f.uuid).and_then(|at| {
                let others = raid_members(self).map(|m| m.uuid).filter(|&u| u != f.uuid && !self.raid_ai.fates.is_down(u));
                others.filter_map(|u| Some((u, dist(at, w.raider_pos(u)?)))).filter(|o| o.1 <= FRENZY_REACH).min_by(|a, b| a.1.total_cmp(&b.1)).map(|o| o.0)
            });
            w.raider_turn_on(f.uuid, true, foe);
            self.raid_ai.frenzied.push(f);
        }
    }

    /// Hands launchers to a few of a big raid's people.
    fn arm_rocketeers(&mut self) {
        let Some(raid) = self.raids.active.as_ref() else {
            self.raid_ai.rockets = Rocketeers::default();
            return;
        };
        let (started, initial) = (raid.started, raid.initial);
        if self.raid_ai.rockets.raid == Some(started) {
            return;
        }
        let torches = &self.raid_ai.fire;
        let people: Vec<u128> = raid_members(self)
            .filter(|m| Kind::of_entity(&m.kind).is_some() && !torches.is_torch_carrier(m.uuid) && raids::member(&m.kind).is_some_and(|m| m.1 != Role::Chief))
            .map(|m| m.uuid)
            .collect();
        let count = if initial < ROCKETEER_RAID { 0 } else { 1 + (initial - ROCKETEER_RAID) / ROCKETEER_EVERY } as usize;
        let first = mix(started ^ self.center[0] as u64) as usize;
        let list = (0..count.min(people.len()))
            .map(|k| {
                let gear = if mix(started ^ k as u64) % 2 == 0 { Gear::TripleLauncher } else { Gear::SiegeLauncher };
                Rocketeer { uuid: people[(first + k) % people.len()], gear, aim: None }
            })
            .collect();
        self.raid_ai.rockets = Rocketeers { raid: Some(started), list };
    }

    fn run_rocketeers(&mut self, w: &mut dyn World, now: u64) {
        let raiding = self.raids.active.as_ref().is_some_and(|r| r.phase == Phase::Raiding);
        for mut r in std::mem::take(&mut self.raid_ai.rockets.list) {
            let pos = w.raider_pos(r.uuid);
            if self.raid_ai.fates.is_down(r.uuid) {
                let at = pos.map(block_of).unwrap_or(self.center);
                self.lay_gear(GearDrop { at, gear: r.gear, quality: Quality::Normal, used: 0 });
                continue;
            }
            if raid_kind(self, r.uuid).is_none() {
                continue;
            }
            let Some(at) = pos.filter(|_| raiding && !raid_fate::out_of_action(self, r.uuid)) else {
                r.aim = None;
                self.raid_ai.rockets.list.push(r);
                continue;
            };
            match r.aim {
                Some(aim) if now >= aim.fire_at => {
                    self.launch(w, r.gear, [at[0], at[1] + 1.5, at[2]], aim.to, r.uuid, true);
                    self.rt.gear.changed = true;
                    continue;
                }
                Some(aim) if now % LOOK == 0 => {
                    w.gear_fx(GearFx::RodCharge, aim.to);
                    w.gear_fx(GearFx::RocketTrail, [at[0], at[1] + 1.5, at[2]]);
                }
                None if now % LOOK == 0 => {
                    let mark = w.raider_mark(r.uuid).filter(|m| self.raider_may_aim_at(m.1));
                    if let Some(foe) = mark.map(|m| m.0).filter(|foe| ROCKETEER_RANGE.contains(&dist(at, *foe)) && raid_move::clear_ray(w, [at[0], at[1] + 1.5, at[2]], [foe[0], foe[1] + 1.0, foe[2]])) {
                        r.aim = Some(RocketAim { to: [foe[0], foe[1] + 0.8, foe[2]], fire_at: now + ROCKETEER_WARMUP });
                        w.raider_glow(r.uuid);
                        w.gear_fx(GearFx::RocketWarning, at);
                        self.rt.jail.notes.push(line!("message.foundry_settlements.rocket_warning", "A raider is aiming a %s! Get your people out of its way!", r.gear.name()));
                    }
                }
                _ => {}
            }
            self.raid_ai.rockets.list.push(r);
        }
    }

    /// Whether a raider's rocket is meant for `who`: the raided settlement's own people and animals, and wild foes.
    fn raider_may_aim_at(&self, who: Struck) -> bool {
        let resident = |p: u128| self.permissions.residents(self.owner).contains(&p);
        match who {
            Struck::Player(p) | Struck::Animal(Owner::Player(p)) => resident(p),
            Struck::Colonist(u) => self.by_uuid(u).is_some(),
            Struck::Animal(Owner::Colony(id)) => id == self.colony_id,
            Struck::Faction(_) | Struck::Guest => false,
            Struck::Foe => true,
        }
    }

    pub(crate) fn carries_launcher(&self) -> bool {
        self.colonists.iter().any(|c| c.utility.as_ref().is_some_and(|u| u.gear.is_launcher()))
    }

    /// A raider died with its launcher unfired.
    pub(crate) fn rocketeer_died(&mut self, uuid: u128, at: Pos) {
        if let Some(k) = self.raid_ai.rockets.list.iter().position(|r| r.uuid == uuid) {
            let gear = self.raid_ai.rockets.list.remove(k).gear;
            self.lay_gear(GearDrop { at, gear, quality: Quality::Normal, used: 0 });
        }
    }

    pub(crate) fn gear_tick(&mut self, w: &mut dyn World, now: u64) {
        for (player, id) in std::mem::take(&mut self.rt.gear.asked) {
            if let Err(why) = self.use_gear(w, player, id, false, now) {
                self.rt.gear.answers.push((player, why.line()));
            }
        }
        if !self.rt.gear.aims.is_empty() {
            self.fire_aims(w, now);
        }
        if !self.rt.gear.rockets.is_empty() {
            self.fly_rockets(w);
        }
        self.arm_rocketeers();
        if !self.raid_ai.rockets.list.is_empty() {
            self.run_rocketeers(w, now);
        }
        if (now + u64::from(self.rt.stagger.unwrap_or(0))) % LOOK != 0 {
            return;
        }
        if !self.raid_ai.frenzied.is_empty() {
            self.run_frenzied(w, now);
        }
        self.smoke.retain(|s| now < s.until);
        for cloud in &self.smoke {
            w.gear_fx(GearFx::Smoke, cloud.at);
        }
        self.land_gear(w);
        let alarmed = self.rt.threats.iter().any(|t| t.hostile);
        for i in 0..self.colonists.len() {
            if (alarmed || self.colonists[i].drafted) && self.warded(i, now) {
                if let Some(at) = w.colonist_pos(self.colonists[i].id) {
                    w.gear_fx(GearFx::Ward, at);
                }
            }
        }
    }
}

fn raid_members(camp: &Camp) -> impl Iterator<Item = &Member> {
    camp.raids.active.iter().flat_map(|r| &r.points).flat_map(|p| &p.members)
}

/// The person `uuid` is in the running raid; None for a beast or anyone else.
fn raid_kind(camp: &Camp, uuid: u128) -> Option<Kind> {
    raid_members(camp).find(|m| m.uuid == uuid).and_then(|m| Kind::of_entity(&m.kind))
}
