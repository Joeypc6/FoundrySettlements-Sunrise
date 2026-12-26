//! PVP1-PVP3: colony opt-in, raid eligibility, party, travel, arrival, plunder and capture.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::pvp_battle::{self, Assault, Battle, Siege, SiegeRt};
use super::{camp::Camp, caravan, line::Line, raid_run, raids, ransom, rules::Rules};
use super::silver::{self, SILVER};
use super::downed_fate::{self, Kidnapped};
use super::kidnap::{self, CaptiveState, DeathCause, KidnappedRecord};
use super::raid_ai::LOOT_STACKS;
use super::{ColonistId, Creature, Pos, Work, World};
use crate::line;

pub const TICKS_PER_MINUTE: u64 = 20 * 60;
pub const TICKS_PER_HOUR: u64 = 60 * TICKS_PER_MINUTE;
/// How long an arrived party holds outside the defender's claim before it heads home.
pub const STAY_TICKS: u64 = 24_000;
const HORN: &str = "foundry_settlements:raid.raid_alert";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColonyPvpState {
    pub pvp_opt_in: bool,
    pub opt_in_changed_at: u64,
    pub last_member_online_at: u64,
    pub last_raided_at: Option<u64>,
    pub last_launched_raid_at: Option<u64>,
    /// The colony's one party that is out.
    pub outgoing: Option<PvpRaid>,
    /// Plunder that is home but has no stockpile room yet.
    pub unstored: BTreeMap<String, u32>,
    /// Ransom silver paid here that has not reached the captor yet.
    pub ransom_due: Vec<RansomDue>,
    /// Raids that ended here whose attacker has not heard the result yet.
    pub raid_reports: Vec<RaidReport>,
    /// Captives this colony holds for others.
    pub held: Vec<HeldCaptive>,
    pub last_held_number: u32,
    /// What a party's camp fires, ladders and leaf bridges replaced at this colony.
    pub camp_fires: Vec<raids::Replaced>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaidReport {
    pub captor: u128,
    pub name: String,
    pub took: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RawRansomDue")]
pub struct RansomDue {
    pub captor: u128,
    pub name: String,
    pub silver: u32,
}

#[derive(Deserialize)]
struct RawRansomDue {
    captor: u128,
    name: String,
    #[serde(default)]
    silver: u32,
    #[serde(default)]
    emeralds: u32,
}

impl From<RawRansomDue> for RansomDue {
    fn from(raw: RawRansomDue) -> Self {
        RansomDue { captor: raw.captor, name: raw.name, silver: raw.silver.saturating_add(silver::from_emeralds(raw.emeralds)) }
    }
}

/// A captive held for another colony; the captive record stays with the colony it was taken from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeldCaptive {
    /// What the captor types, unique in this colony.
    pub number: u32,
    pub home: u128,
    pub colony: String,
    pub record_id: u32,
    pub name: String,
    pub look: u128,
    /// The stand-in in a cell here.
    pub prisoner: Option<ColonistId>,
    /// The party that took it is back, so a cell may take it.
    pub arrived: bool,
    pub released: bool,
    pub died: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PvpPhase {
    #[default]
    Marching,
    Arrived,
    Returning,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PvpRaid {
    pub target_owner: u128,
    pub target_name: String,
    pub party: Vec<ColonistId>,
    pub phase: PvpPhase,
    /// When the phase ends: arrival, the end of the stay, or home.
    pub until: u64,
    pub travel_ticks: u64,
    /// Outside the defender's claim, on the attacker's side.
    pub approach: Pos,
    /// The party's entities were moved to the defender.
    pub landed: bool,
    /// Plunder carried home, by item.
    pub loot: BTreeMap<String, u32>,
    pub battle: Battle,
}

/// What a withdrawing party takes from a colony, carried out by that colony's own tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seizure {
    pub captor: u128,
    pub captor_name: String,
    pub stacks: usize,
    pub captives: usize,
    /// Who can be captured; `None` means any downed colonist.
    pub only: Option<Vec<ColonistId>>,
}

/// What a command or window click asks for; the world tick checks and does it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    OptIn(bool),
    Launch { owner: u128, name: String },
    Recall,
    Demand { captive: String, silver: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub owner: u128,
    pub name: String,
    pub refusal: Option<Refusal>,
}

/// Another colony's party marching on or standing at this one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incoming {
    pub from: String,
    pub approach: Pos,
    pub until: u64,
}

/// Unsaved: the picked party, the queued asks and what the window lists.
#[derive(Clone, Debug, Default)]
pub struct PvpRt {
    pub party: Vec<ColonistId>,
    pub asks: Vec<Ask>,
    pub targets: Vec<Target>,
    pub incoming: Vec<Incoming>,
    pub horn: bool,
    pub seizures: Vec<Seizure>,
    /// Plunder taken here, waiting to join the captor's party: (captor, colony, item, count).
    pub seized: Vec<(u128, String, String, u32)>,
    pub assault: Option<Assault>,
    pub siege: Option<Siege>,
    /// The assault's foes as creatures, for the party's own fights.
    pub foes: Vec<Creature>,
    pub battle: SiegeRt,
}

impl ColonyPvpState {
    pub fn set_opt_in(&mut self, enabled: bool, now: u64, raid_in_progress: bool, rules: &Rules) -> Result<(), Refusal> {
        if !enabled && self.pvp_opt_in {
            if raid_in_progress {
                return Err(Refusal::OptInLockedDuringRaid);
            }
            let lock = rules.pvp_offline_grace_minutes.max(0) as u64 * TICKS_PER_MINUTE;
            if now.saturating_sub(self.opt_in_changed_at) < lock {
                return Err(Refusal::OptInGraceActive);
            }
        }
        if self.pvp_opt_in != enabled {
            self.pvp_opt_in = enabled;
            self.opt_in_changed_at = now;
        }
        Ok(())
    }

    /// Whether colonist `id` here is another colony's captive.
    pub fn holds(&self, id: ColonistId) -> bool {
        self.held.iter().any(|h| h.prisoner == Some(id))
    }

    pub(crate) fn note_death(&mut self, id: ColonistId) {
        if let Some(h) = self.held.iter_mut().find(|h| h.prisoner == Some(id)) {
            h.died = true;
        }
    }

    pub fn note_member_online(&mut self, now: u64) {
        self.last_member_online_at = now;
    }

    pub fn note_raid_launched(&mut self, now: u64) {
        self.last_launched_raid_at = Some(now);
    }

    pub fn note_raid_received(&mut self, now: u64) {
        self.last_raided_at = Some(now);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    ServerDisabled,
    AttackerOptedOut,
    DefenderOptedOut,
    SameOwner,
    Allied,
    DefenderOffline,
    AttackerCooldown,
    DefenderCooldown,
    DefenderAlreadyRaided,
    OptInLockedDuringRaid,
    OptInGraceActive,
    AlreadyOut,
    EmptyParty,
    PartyTooLarge,
    MemberUnavailable,
    TargetGone,
    NoSuchCaptive,
    DemandOpen,
    BadRansom,
    Pact,
}

impl Refusal {
    pub fn line(self) -> Line {
        match self {
            Self::ServerDisabled => line!("message.foundry_settlements.pvp_server_disabled", "Colony PvP raids are disabled by the server."),
            Self::AttackerOptedOut => line!("message.foundry_settlements.pvp_attacker_opted_out", "Your colony has not opted in to PvP raids."),
            Self::DefenderOptedOut => line!("message.foundry_settlements.pvp_defender_opted_out", "That colony has not opted in to PvP raids."),
            Self::SameOwner => line!("message.foundry_settlements.pvp_same_owner", "You cannot raid a colony owned by the same player."),
            Self::Allied => line!("message.foundry_settlements.pvp_allied", "You cannot raid an allied colony."),
            Self::DefenderOffline => line!("message.foundry_settlements.pvp_defender_offline", "That colony is protected while its owner and officers are offline."),
            Self::AttackerCooldown => line!("message.foundry_settlements.pvp_attacker_cooldown", "Your colony is still on its outgoing raid cooldown."),
            Self::DefenderCooldown => line!("message.foundry_settlements.pvp_defender_cooldown", "That colony is still protected by its recent raid cooldown."),
            Self::DefenderAlreadyRaided => line!("message.foundry_settlements.pvp_defender_already_raided", "That colony already has an active PvP raid."),
            Self::OptInLockedDuringRaid => line!("message.foundry_settlements.pvp_opt_in_locked", "PvP opt-in cannot be changed during an active or incoming raid."),
            Self::OptInGraceActive => line!("message.foundry_settlements.pvp_opt_in_grace", "PvP opt-in cannot be disabled during its protection grace period."),
            Self::AlreadyOut => line!("message.foundry_settlements.pvp_already_out", "Your colony already has a PvP raid party out."),
            Self::EmptyParty => line!("message.foundry_settlements.pvp_empty_party", "Pick at least one guard or drafted colonist first."),
            Self::PartyTooLarge => line!("message.foundry_settlements.pvp_party_too_large", "The raid party is larger than the server allows."),
            Self::MemberUnavailable => line!("message.foundry_settlements.pvp_member_unavailable", "A picked colonist cannot go on a raid right now."),
            Self::TargetGone => line!("message.foundry_settlements.pvp_target_gone", "There is no such colony to raid."),
            Self::NoSuchCaptive => line!("message.foundry_settlements.pvp_no_captive", "Your colony holds no captive by that name."),
            Self::DemandOpen => line!("message.foundry_settlements.pvp_demand_open", "A ransom demand for that captive is still open."),
            Self::BadRansom => line!("message.foundry_settlements.pvp_bad_ransom", "A ransom must be from 1 to %s silver.", ransom::MAX_PVP_RANSOM),
            Self::Pact => line!("message.foundry_settlements.pvp_pact", "A non-aggression pact holds between your colonies."),
        }
    }
}

pub struct Eligibility<'a> {
    pub rules: &'a Rules,
    pub attacker: &'a Camp,
    pub defender: &'a Camp,
    pub defender_owner_or_officer_online: bool,
    pub allied: bool,
    pub pact: bool,
    pub defender_has_active_raid: bool,
    pub now: u64,
}

pub fn eligibility(input: Eligibility<'_>) -> Result<(), Refusal> {
    let Eligibility { rules, attacker, defender, defender_owner_or_officer_online, allied, pact, defender_has_active_raid, now } = input;
    if !rules.pvp_raids_enabled {
        return Err(Refusal::ServerDisabled);
    }
    if !attacker.pvp.pvp_opt_in {
        return Err(Refusal::AttackerOptedOut);
    }
    if !defender.pvp.pvp_opt_in {
        return Err(Refusal::DefenderOptedOut);
    }
    if attacker.owner == defender.owner {
        return Err(Refusal::SameOwner);
    }
    if allied {
        return Err(Refusal::Allied);
    }
    if pact {
        return Err(Refusal::Pact);
    }
    if offline_protected(rules, defender, defender_owner_or_officer_online, now) {
        return Err(Refusal::DefenderOffline);
    }
    if defender_has_active_raid {
        return Err(Refusal::DefenderAlreadyRaided);
    }
    if cooldown_active(attacker.pvp.last_launched_raid_at, now, rules.pvp_attacker_cooldown_hours) {
        return Err(Refusal::AttackerCooldown);
    }
    if cooldown_active(defender.pvp.last_raided_at, now, rules.pvp_target_cooldown_hours) {
        return Err(Refusal::DefenderCooldown);
    }
    Ok(())
}

fn offline_protected(rules: &Rules, defender: &Camp, online: bool, now: u64) -> bool {
    let grace = rules.pvp_offline_grace_minutes.max(0) as u64 * TICKS_PER_MINUTE;
    rules.pvp_offline_protection && !online && now.saturating_sub(defender.pvp.last_member_online_at) > grace
}

/// Whether the defender became protected while the party was out.
fn shielded(camps: &[Camp], a: usize, d: usize, rules: &Rules, online: &dyn Fn(&[u128]) -> bool, now: u64) -> bool {
    let (attacker, defender) = (&camps[a], &camps[d]);
    !defender.pvp.pvp_opt_in || allied(attacker, defender) || super::comms::pact(attacker, defender, now) || offline_protected(rules, defender, online(&defender.permissions.managers(defender.owner)), now)
}

fn cooldown_active(last: Option<u64>, now: u64, hours: i32) -> bool {
    last.is_some_and(|at| now < at.saturating_add(hours.max(0) as u64 * TICKS_PER_HOUR))
}

pub(super) fn heart(camp: &Camp) -> Pos {
    camp.hall.unwrap_or(camp.center)
}

pub(super) fn is_target(camp: &Camp, raid: &PvpRaid) -> bool {
    camp.owner == raid.target_owner && camp.name == raid.target_name
}

pub(super) fn allied(a: &Camp, b: &Camp) -> bool {
    let friendly = |camp: &Camp, other: u128| camp.permissions.is_member(other, camp.owner);
    friendly(a, b.owner) || friendly(b, a.owner)
}

/// Whether a PvP party of one of the two is out against the other, and they are not allied.
pub fn at_war(a: &Camp, b: &Camp) -> bool {
    let out = |from: &Camp, to: &Camp| from.pvp.outgoing.as_ref().is_some_and(|r| r.phase != PvpPhase::Returning && is_target(to, r));
    (out(a, b) || out(b, a)) && !allied(a, b)
}

/// Whether real players are raiding across `camps[i]`'s border, either way: its time runs on then.
pub fn involved(camps: &[Camp], i: usize) -> bool {
    camps[i].pvp.outgoing.is_some() || targeted(camps, i)
}

/// A party is on its way to `camps[i]` or standing there.
fn targeted(camps: &[Camp], i: usize) -> bool {
    camps.iter().any(|c| c.pvp.outgoing.as_ref().is_some_and(|r| r.phase != PvpPhase::Returning && is_target(&camps[i], r)))
}

impl Camp {
    /// Whether colonist `i` is out with the PvP party.
    pub(crate) fn colonist_away_on_pvp(&self, i: usize) -> bool {
        self.on_pvp_party(self.colonists[i].id)
    }

    pub(crate) fn on_pvp_party(&self, id: ColonistId) -> bool {
        self.pvp.outgoing.as_ref().is_some_and(|r| r.party.contains(&id))
    }

    /// Healthy guards and drafted civilians who are at home.
    pub fn pvp_candidate(&self, i: usize) -> bool {
        let c = &self.colonists[i];
        (c.hired == Some(Work::Guard) || c.drafted)
            && caravan::eligible_colonist(self, c, self.rt.last_tick.unwrap_or(0))
    }

    pub fn pvp_toggle_member(&mut self, id: ColonistId) {
        if let Some(at) = self.rt.pvp.party.iter().position(|&m| m == id) {
            self.rt.pvp.party.remove(at);
        } else if self.index(id).is_some_and(|i| self.pvp_candidate(i)) {
            self.rt.pvp.party.push(id);
        }
    }
}

fn check(camps: &[Camp], a: usize, d: usize, rules: &Rules, online: &dyn Fn(&[u128]) -> bool, now: u64) -> Result<(), Refusal> {
    let (attacker, defender) = (&camps[a], &camps[d]);
    eligibility(Eligibility {
        rules,
        attacker,
        defender,
        defender_owner_or_officer_online: online(&defender.permissions.managers(defender.owner)),
        allied: allied(attacker, defender),
        pact: super::comms::pact(attacker, defender, now),
        defender_has_active_raid: targeted(camps, d),
        now,
    })
}

/// The cell the party gathers at: two chunks past the claim, toward the attacker.
fn approach(defender: &Camp, from: Pos) -> Pos {
    let to = heart(defender);
    let (dx, dz) = (f64::from(from[0] - to[0]), f64::from(from[2] - to[2]));
    let longest = dx.abs().max(dz.abs());
    let (ux, uz) = if longest < 1.0 { (1.0, 0.0) } else { (dx / longest, dz / longest) };
    let out = f64::from((defender.claim_radius + 2) * 16 + 16);
    let c = defender.center;
    [c[0] + (ux * out).round() as i32, to[1], c[2] + (uz * out).round() as i32]
}

/// Sends the picked party of `camps[a]` against `camps[d]`.
pub fn launch(camps: &mut [Camp], a: usize, d: usize, rules: &Rules, online: &dyn Fn(&[u128]) -> bool, now: u64) -> Result<(), Refusal> {
    let attacker = &camps[a];
    if attacker.pvp.outgoing.is_some() {
        return Err(Refusal::AlreadyOut);
    }
    let party = attacker.rt.pvp.party.clone();
    if party.is_empty() {
        return Err(Refusal::EmptyParty);
    }
    if party.len() > rules.pvp_max_party_size.max(0) as usize {
        return Err(Refusal::PartyTooLarge);
    }
    if !party.iter().all(|&id| attacker.index(id).is_some_and(|i| attacker.pvp_candidate(i))) {
        return Err(Refusal::MemberUnavailable);
    }
    check(camps, a, d, rules, online, now)?;
    let from = heart(&camps[a]);
    let travel_ticks = caravan::travel_ticks_for(from, heart(&camps[d]), 1.0);
    let raid = PvpRaid {
        target_owner: camps[d].owner,
        target_name: camps[d].name.clone(),
        party: party.clone(),
        phase: PvpPhase::Marching,
        until: now.saturating_add(travel_ticks),
        travel_ticks,
        approach: approach(&camps[d], from),
        landed: false,
        loot: BTreeMap::new(),
        battle: Battle::default(),
    };
    let attacker = &mut camps[a];
    for id in party {
        if let Some(i) = attacker.index(id) {
            attacker.abort(i);
            attacker.colonists[i].drafted = false;
            attacker.colonists[i].duty = None;
        }
    }
    attacker.pvp.outgoing = Some(raid);
    attacker.pvp.note_raid_launched(now);
    attacker.rt.pvp.party.clear();
    attacker.rt.replan = true;
    let from_name = attacker.name.clone();
    let to_name = camps[d].name.clone();
    let to_name_again = to_name.clone();
    camps[a].rt.jail.notes.push(line!("message.foundry_settlements.pvp_departed", "Your raid party set out for %s.", to_name));
    let note = line!("message.foundry_settlements.pvp_incoming", "%s has sent a raid party against %s! Prepare your defences.", from_name, to_name_again);
    camps[d].rt.jail.notes.push(note);
    camps[d].rt.pvp.horn = true;
    Ok(())
}

pub(super) fn turn_back(raid: &mut PvpRaid, now: u64) {
    let ticks = match raid.phase {
        PvpPhase::Marching => raid.travel_ticks.saturating_sub(raid.until.saturating_sub(now)),
        _ => raid.travel_ticks,
    };
    raid.phase = PvpPhase::Returning;
    raid.until = now.saturating_add(ticks);
}

/// The party leaves the defender: a won battle's able ones carry plunder and captives, the downed are left behind.
fn withdraw(camps: &mut [Camp], a: usize, rules: &Rules, now: u64) {
    let Some(raid) = camps[a].pvp.outgoing.clone() else { return };
    let target = camps.iter().position(|c| is_target(c, &raid));
    if let Some(d) = target.filter(|_| rules.pvp_raids_enabled && raid.phase == PvpPhase::Arrived && raid.landed) {
        let downed: Vec<ColonistId> = raid.party.iter().copied().filter(|&id| camps[a].colonist_downed(id)).collect();
        let able = if raid.battle.won { raid.party.len() - downed.len() } else { 0 };
        let order = Seizure {
            captor: camps[a].owner,
            captor_name: camps[a].name.clone(),
            stacks: able * LOOT_STACKS,
            captives: if rules.pvp_allow_kidnap { able } else { 0 },
            only: None,
        };
        let left = Seizure {
            captor: camps[d].owner,
            captor_name: camps[d].name.clone(),
            stacks: 0,
            captives: if rules.pvp_allow_kidnap { downed.len() } else { 0 },
            only: Some(downed),
        };
        camps[d].rt.pvp.seizures.push(order);
        camps[a].rt.pvp.seizures.push(left);
    }
    if let Some(raid) = camps[a].pvp.outgoing.as_mut() {
        turn_back(raid, now);
    }
}

fn answer(camps: &mut [Camp], a: usize, ask: Ask, rules: &Rules, online: &dyn Fn(&[u128]) -> bool, now: u64) -> Result<(), Refusal> {
    match ask {
        Ask::OptIn(on) => {
            let busy = camps[a].pvp.outgoing.is_some() || targeted(camps, a);
            camps[a].pvp.set_opt_in(on, now, busy, rules)
        }
        Ask::Launch { owner, name } => {
            let d = (0..camps.len()).find(|&d| d != a && camps[d].owner == owner && camps[d].name == name).ok_or(Refusal::TargetGone)?;
            launch(camps, a, d, rules, online, now)
        }
        Ask::Recall => {
            if camps[a].pvp.outgoing.as_ref().is_some_and(|r| r.phase != PvpPhase::Returning) {
                withdraw(camps, a, rules, now);
            }
            Ok(())
        }
        Ask::Demand { captive, silver } => demand(camps, a, &captive, silver),
    }
}

/// The captor `camps[a]` asks the colony it took `captive` (a name or its number) from for `silver`.
fn demand(camps: &mut [Camp], a: usize, captive: &str, silver: u32) -> Result<(), Refusal> {
    if !(1..=ransom::MAX_PVP_RANSOM).contains(&silver) {
        return Err(Refusal::BadRansom);
    }
    let (owner, captor) = (camps[a].owner, camps[a].name.clone());
    let spaced = captive.replace('_', " ");
    let number = captive.parse::<u32>().ok();
    let found: Vec<HeldCaptive> = camps[a]
        .pvp
        .held
        .iter()
        .filter(|h| !h.released && !h.died)
        .filter(|h| match number {
            Some(n) => h.number == n,
            None => h.name.eq_ignore_ascii_case(captive) || h.name.eq_ignore_ascii_case(&spaced),
        })
        .cloned()
        .collect();
    let held = match found.as_slice() {
        [] => return Err(Refusal::NoSuchCaptive),
        [one] => one,
        many => {
            let numbers = many.iter().map(|h| h.number.to_string()).collect::<Vec<_>>().join(", ");
            let name = many[0].name.clone();
            camps[a].rt.jail.notes.push(line!("message.foundry_settlements.pvp_same_name", "Several captives are named %s: use their number (%s).", name, numbers));
            return Ok(());
        }
    };
    let d = camps.iter().position(|c| c.owner == held.home && c.name == held.colony).ok_or(Refusal::NoSuchCaptive)?;
    let i = camps[d]
        .kidnapped
        .iter()
        .position(|r| r.info.record_id == held.record_id && r.state == CaptiveState::Captured { by: owner })
        .ok_or(Refusal::NoSuchCaptive)?;
    let hours = camps[d].rt.rules.captive_ransom_hours.max(1) as u32;
    if !ransom::captor_demand(&mut camps[d].kidnapped[i], silver, hours) {
        return Err(Refusal::DemandOpen);
    }
    let name = camps[d].kidnapped[i].info.name.clone();
    let id = held.record_id.to_string();
    camps[a].rt.jail.notes.push(line!("message.foundry_settlements.pvp_demand_sent", "Demanded %s silver for %s.", silver, name.clone()));
    camps[d].rt.jail.notes.push(line!(
        "message.foundry_settlements.pvp_ransom_demand",
        "%s demands %s silver for %s (%s h left; /foundry ransom pay %s).",
        captor,
        silver,
        name,
        hours,
        id
    ));
    Ok(())
}

/// Matches what each colony holds against the captive records the others keep.
fn reconcile(camps: &mut [Camp]) -> bool {
    let mut changed = false;
    for a in 0..camps.len() {
        let by = camps[a].owner;
        let mut held = std::mem::take(&mut camps[a].pvp.held);
        held.retain_mut(|h| {
            let record = camps
                .iter_mut()
                .filter(|c| c.owner == h.home && c.name == h.colony)
                .flat_map(|c| c.kidnapped.iter_mut())
                .find(|r| r.info.record_id == h.record_id && r.state == CaptiveState::Captured { by });
            if h.died {
                if let Some(rec) = record {
                    rec.state = CaptiveState::Dead { cause: DeathCause::Wounds };
                    rec.state_hour = rec.hours;
                    rec.demand = None;
                }
                changed = true;
                return false;
            }
            if record.is_none() && !h.released {
                h.released = true;
                changed = true;
            }
            !h.released || h.prisoner.is_some()
        });
        camps[a].pvp.held = held;
    }
    for d in 0..camps.len() {
        let (home, colony) = (camps[d].owner, camps[d].name.clone());
        let taken: Vec<(u128, String, u32, String, u128)> = camps[d]
            .kidnapped
            .iter()
            .filter_map(|r| match r.state {
                CaptiveState::Captured { by } => Some((by, r.info.by_kind.clone(), r.info.record_id, r.info.name.clone(), r.look)),
                _ => None,
            })
            .collect();
        for (by, captor, record_id, name, look) in taken {
            let Some(a) = camps.iter().position(|c| c.owner == by && c.name == captor) else { continue };
            let pvp = &mut camps[a].pvp;
            if pvp.held.iter().any(|h| !h.released && h.home == home && h.colony == colony && h.record_id == record_id) {
                continue;
            }
            pvp.last_held_number += 1;
            let number = pvp.last_held_number;
            pvp.held.push(HeldCaptive { number, home, colony: colony.clone(), record_id, name: name.clone(), look, ..HeldCaptive::default() });
            camps[a].rt.jail.notes.push(line!("message.foundry_settlements.pvp_holding", "You hold %s (captive %s). Ask for a ransom with /foundry ransom demand %s <silver>.", name, number, number));
            changed = true;
        }
    }
    for camp in camps.iter_mut() {
        let returning = camp.pvp.outgoing.as_ref().filter(|r| r.phase == PvpPhase::Returning).map(|r| (r.target_owner, r.target_name.clone()));
        for h in camp.pvp.held.iter_mut().filter(|h| !h.arrived) {
            if returning.as_ref().is_none_or(|(owner, name)| *owner != h.home || *name != h.colony) {
                h.arrived = true;
                changed = true;
            }
        }
    }
    changed
}

/// Hands paid ransoms to their captors; a captor colony that is gone means a refund.
fn deliver_ransoms(camps: &mut [Camp]) -> bool {
    let mut changed = false;
    for d in 0..camps.len() {
        for due in std::mem::take(&mut camps[d].pvp.ransom_due) {
            let to = camps.iter().position(|c| c.owner == due.captor && c.name == due.name);
            if to.is_none() {
                camps[d].rt.jail.notes.push(line!("message.foundry_settlements.pvp_ransom_refunded", "%s no longer exists; %s silver was returned.", due.name, due.silver));
            }
            *camps[to.unwrap_or(d)].pvp.unstored.entry(SILVER.to_owned()).or_default() += due.silver;
            changed = true;
        }
    }
    changed
}

/// `/foundry debug pvpraid`: all of `camps[a]` take up guard, both sides opt in, and they set out against `camps[d]`.
pub fn debug_raid(camps: &mut [Camp], a: usize, d: usize) {
    camps[d].pvp.pvp_opt_in = true;
    let ask = Ask::Launch { owner: camps[d].owner, name: camps[d].name.clone() };
    let rival = &mut camps[a];
    rival.pvp.pvp_opt_in = true;
    for c in &mut rival.colonists {
        c.hired = Some(Work::Guard);
    }
    rival.rt.pvp.party = rival.colonists.iter().map(|c| c.id).collect();
    rival.rt.pvp.asks.push(ask);
}

/// The part of a PvP raid that spans colonies; true when saved state changed.
pub fn tick(camps: &mut [Camp], rules: &Rules, online: &dyn Fn(&[u128]) -> bool, now: u64) -> bool {
    let mut changed = deliver_ransoms(camps);
    for d in 0..camps.len() {
        for (captor, name, item, n) in std::mem::take(&mut camps[d].rt.pvp.seized) {
            if let Some(home) = camps.iter_mut().find(|c| c.owner == captor && c.name == name) {
                let loot = home.pvp.outgoing.as_mut().map_or(&mut home.pvp.unstored, |raid| &mut raid.loot);
                *loot.entry(item).or_default() += n;
                changed = true;
            }
        }
    }
    changed |= reconcile(camps);
    for d in 0..camps.len() {
        for report in std::mem::take(&mut camps[d].pvp.raid_reports) {
            if let Some(home) = camps.iter_mut().find(|c| c.owner == report.captor && c.name == report.name) {
                home.on_own_raid_ended(report.took, now);
            }
            changed = true;
        }
    }
    for camp in camps.iter_mut() {
        if online(&camp.permissions.managers(camp.owner)) {
            camp.pvp.note_member_online(now);
        }
    }
    for a in 0..camps.len() {
        for ask in std::mem::take(&mut camps[a].rt.pvp.asks) {
            match answer(camps, a, ask, rules, online, now) {
                Ok(()) => changed = true,
                Err(refusal) => camps[a].rt.jail.notes.push(refusal.line()),
            }
        }
    }
    for a in 0..camps.len() {
        let Some(raid) = camps[a].pvp.outgoing.as_ref() else { continue };
        if raid.phase == PvpPhase::Returning {
            continue;
        }
        let target = camps.iter().position(|c| is_target(c, raid));
        let (arrived, waited) = (raid.phase == PvpPhase::Marching && now >= raid.until, raid.phase == PvpPhase::Arrived && now >= raid.until);
        let won = raid.phase == PvpPhase::Arrived && raid.battle.won;
        let landed = raid.phase == PvpPhase::Arrived && raid.landed;
        let beaten = pvp_battle::beaten(&camps[a]);
        let protected = target.is_some_and(|d| shielded(camps, a, d, rules, online, now));
        match target.filter(|_| rules.pvp_raids_enabled && !protected) {
            Some(d) if arrived => {
                let at = heart(&camps[d]);
                if let Some(raid) = camps[a].pvp.outgoing.as_mut() {
                    raid.phase = PvpPhase::Arrived;
                    raid.until = now.saturating_add(STAY_TICKS);
                    raid.battle = Battle::arrive(now, raid.party.len(), raid.approach, at);
                }
                let (from, to) = (camps[a].name.clone(), camps[d].name.clone());
                camps[d].pvp.note_raid_received(now);
                camps[d].rt.jail.notes.push(line!("message.foundry_settlements.pvp_arrived", "The raid party of %s has arrived at %s!", from, to));
                camps[d].rt.pvp.horn = true;
                changed = true;
            }
            Some(_) if !waited && !beaten && !won => {}
            _ => {
                let wiped = camps[a].pvp.outgoing.as_ref().is_some_and(|r| r.party.is_empty());
                if !protected {
                    withdraw(camps, a, rules, now);
                } else if let Some(raid) = camps[a].pvp.outgoing.as_mut() {
                    turn_back(raid, now);
                }
                if !wiped {
                    let note = if protected {
                        line!("message.foundry_settlements.pvp_protected", "That colony is protected now. Your raid party is heading home with nothing.")
                    } else if won {
                        line!("message.foundry_settlements.pvp_sacked", "Your raid party sacked their stores and is heading home.")
                    } else if beaten {
                        line!("message.foundry_settlements.pvp_beaten", "Your raid party was beaten back.")
                    } else {
                        line!("message.foundry_settlements.pvp_turned_back", "Your raid party is heading home.")
                    };
                    camps[a].rt.jail.notes.push(note);
                }
                if let Some(d) = target.filter(|_| landed && !won) {
                    let from = camps[a].name.clone();
                    camps[d].rt.jail.notes.push(line!("message.foundry_settlements.pvp_driven_off", "The raiders of %s are leaving with nothing.", from));
                }
                changed = true;
            }
        }
    }
    pvp_battle::brief(camps, now);
    let targets: Vec<Vec<Target>> = (0..camps.len())
        .map(|a| {
            if !rules.pvp_raids_enabled {
                return Vec::new();
            }
            (0..camps.len())
                .filter(|&d| camps[d].owner != camps[a].owner)
                .map(|d| Target { owner: camps[d].owner, name: camps[d].name.clone(), refusal: check(camps, a, d, rules, online, now).err() })
                .collect()
        })
        .collect();
    let incoming: Vec<Vec<Incoming>> = camps
        .iter()
        .map(|d| {
            camps
                .iter()
                .filter_map(|a| {
                    let raid = a.pvp.outgoing.as_ref().filter(|r| r.phase != PvpPhase::Returning && is_target(d, r))?;
                    Some(Incoming { from: a.name.clone(), approach: raid.approach, until: raid.until })
                })
                .collect()
        })
        .collect();
    for ((camp, list), coming) in camps.iter_mut().zip(targets).zip(incoming) {
        camp.rt.pvp.targets = list;
        camp.rt.pvp.incoming = coming;
    }
    changed
}

fn standing(at: Pos) -> [f64; 3] {
    [f64::from(at[0]) + 0.5, f64::from(at[1]), f64::from(at[2]) + 0.5]
}

/// Takes whole stacks from the colony's unlocked stockpiles.
fn plunder(camp: &mut Camp, w: &mut dyn World, order: &Seizure) -> u32 {
    let mut left = order.stacks;
    let mut total = 0;
    let open: Vec<Pos> = camp.rt.stockpiles.iter().copied().filter(|&p| !w.is_colony_storage(p) || camp.may_use_colony_chest(w, p)).collect();
    for at in open {
        for (item, have) in w.plain_container(at).unwrap_or_default() {
            let mut have = have;
            while left > 0 && have > 0 {
                let got = w.stock_take_plain(at, &item, have.min(64));
                if got == 0 {
                    break;
                }
                have -= got.min(have);
                left -= 1;
                total += got;
                camp.rt.pvp.seized.push((order.captor, order.captor_name.clone(), item.clone(), got));
            }
        }
    }
    if total > 0 {
        camp.rt.jail.notes.push(line!("message.foundry_settlements.pvp_plundered", "Raiders of %s carried off %s items from your stockpiles.", order.captor_name.clone(), total));
    }
    total
}

/// Puts downed colonists into captive records held by the captor colony.
fn capture(camp: &mut Camp, w: &mut dyn World, order: &Seizure, now: u64) -> usize {
    let room = (camp.rt.rules.captive_max_records.max(1) as usize).saturating_sub(camp.kidnapped.len());
    let taken: Vec<ColonistId> = camp
        .colonists
        .iter()
        .filter(|c| c.prisoner.is_none() && !c.is_child(now) && camp.colonist_downed(c.id))
        .map(|c| c.id)
        .filter(|id| order.only.as_ref().is_none_or(|only| only.contains(id)))
        .filter(|&id| w.colonist_pos(id).is_some())
        .take(order.captives.min(room))
        .collect();
    let count = taken.len();
    for id in taken {
        let Some(i) = camp.index(id) else { continue };
        let at = w.colonist_pos(id).map_or_else(|| heart(camp), |p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]);
        kidnap::drop_belongings(camp, w, id, at);
        let mut saved = camp.colonists[i].clone();
        let look = saved.look_id();
        let name = saved.name.clone();
        let info = Kidnapped {
            record_id: id.0,
            name: name.clone(),
            faction: kidnap::COLONY_CAPTOR,
            by_kind: order.captor_name.clone(),
            since: now,
            ransom: downed_fate::ransom_cost(saved.level()),
            demanded: false,
        };
        kidnap::slim(&mut saved);
        let mut record = KidnappedRecord::new(info, saved, look, now);
        record.state = CaptiveState::Captured { by: order.captor };
        camp.kidnapped.push(record);
        w.dismiss(id);
        camp.colonist_taken_at(id, now);
        camp.rt.jail.notes.push(line!("message.foundry_settlements.pvp_captured", "%s was captured by %s.", name, order.captor_name.clone()));
    }
    count
}

/// Puts arrived captives in free cells and lets go of those no longer held.
fn keep_captives(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let mut held = std::mem::take(&mut camp.pvp.held);
    held.retain_mut(|h| {
        let standing_in = h.prisoner.filter(|&id| camp.index(id).is_some());
        if h.released {
            if let Some(id) = standing_in {
                w.dismiss(id);
                camp.remove(id);
            }
            return false;
        }
        if h.died || !h.arrived || standing_in.is_some() {
            return true;
        }
        h.prisoner = None;
        let cells = camp.jail_cells();
        let Some(cot) = camp.free_cot(&cells) else { return true };
        let Ok(uuid) = w.jail(&h.name, cot) else { return true };
        let id = camp.add_stranger(uuid, &h.name, cot, now);
        if let Some(i) = camp.index(id) {
            camp.colonists[i].look_uuid = Some(h.look);
        }
        h.prisoner = Some(id);
        camp.rt.jail.notes.push(line!("message.foundry_settlements.pvp_locked", "%s was locked in a cell (captive %s).", h.name.clone(), h.number));
        true
    });
    camp.pvp.held = held;
}

/// Moves home plunder into the stockpiles; what does not fit stays saved for later.
fn store(camp: &mut Camp, w: &mut dyn World) {
    for (item, n) in &mut camp.pvp.unstored {
        for &at in &camp.rt.stockpiles {
            if *n == 0 {
                break;
            }
            *n -= w.stock_give(at, item, *n).min(*n);
        }
    }
    camp.pvp.unstored.retain(|_, n| *n > 0);
}

fn unload(camp: &mut Camp, loot: BTreeMap<String, u32>) {
    for (item, n) in loot {
        *camp.pvp.unstored.entry(item).or_default() += n;
    }
}

/// The part that moves colonists and goods: seizures, onto the defender's edge, and home again.
pub(crate) fn camp_tick(camp: &mut Camp, w: &mut dyn World) {
    if std::mem::take(&mut camp.rt.pvp.horn) {
        w.raid_sound(&raid_run::receivers(camp), HORN);
    }
    for order in std::mem::take(&mut camp.rt.pvp.seizures) {
        let now = w.time();
        let items = plunder(camp, w, &order);
        let captives = capture(camp, w, &order, now);
        // The order against this colony ends the raid; `only` marks the raiders left behind.
        if order.only.is_none() {
            let took = items > 0 || captives > 0;
            if took {
                camp.on_raiders_broke_us(now);
            } else {
                camp.on_raid_held_off(now);
            }
            camp.pvp.raid_reports.push(RaidReport { captor: order.captor, name: order.captor_name, took });
        }
    }
    if !camp.pvp.unstored.is_empty() {
        store(camp, w);
    }
    if !camp.pvp.held.is_empty() {
        let now = w.time();
        keep_captives(camp, w, now);
    }
    pvp_battle::siege_tick(camp, w);
    pvp_battle::assault_tick(camp, w);
    let Some(mut raid) = camp.pvp.outgoing.take() else { return };
    raid.party.retain(|&id| camp.index(id).is_some());
    let now = w.time();
    let loaded = raid.party.iter().all(|&id| w.colonist_pos(id).is_some());
    match raid.phase {
        PvpPhase::Arrived if !raid.landed && loaded => {
            if let Some(cell) = raids::floor_near(w, raid.approach, 12, 32) {
                for &id in &raid.party {
                    w.place_colonist(id, standing(cell));
                }
                raid.landed = true;
            }
        }
        PvpPhase::Returning if now >= raid.until => {
            let home = if raid.landed { raids::floor_near(w, heart(camp), 8, 8) } else { None };
            if !raid.landed || (loaded && home.is_some()) {
                if let Some(cell) = home {
                    for &id in &raid.party {
                        w.place_colonist(id, standing(cell));
                    }
                }
                for &id in &raid.party {
                    if let Some(i) = camp.index(id) {
                        camp.abort(i);
                    }
                }
                unload(camp, raid.loot);
                store(camp, w);
                camp.rt.jail.notes.push(line!("message.foundry_settlements.pvp_home", "Your raid party is home."));
                camp.rt.replan = true;
                return;
            }
        }
        _ => {}
    }
    // A party killed to the last at the target stays until the world tick ends the raid for both colonies.
    if raid.party.is_empty() && !(raid.phase == PvpPhase::Arrived && raid.landed) {
        unload(camp, raid.loot);
    } else {
        camp.pvp.outgoing = Some(raid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camps() -> (Camp, Camp, Rules) {
        let mut attacker = Camp::new(1, "Ashford", [0, 64, 0]);
        let mut defender = Camp::new(2, "Brook", [100, 64, 0]);
        attacker.pvp.pvp_opt_in = true;
        defender.pvp.pvp_opt_in = true;
        let mut rules = Rules::default();
        rules.pvp_raids_enabled = true;
        (attacker, defender, rules)
    }

    fn request<'a>(rules: &'a Rules, attacker: &'a Camp, defender: &'a Camp, now: u64) -> Eligibility<'a> {
        Eligibility { rules, attacker, defender, defender_owner_or_officer_online: true, allied: false, pact: false, defender_has_active_raid: false, now }
    }

    #[test]
    fn server_and_both_colonies_must_opt_in() {
        let (mut attacker, mut defender, mut rules) = camps();
        rules.pvp_raids_enabled = false;
        assert_eq!(eligibility(request(&rules, &attacker, &defender, 0)), Err(Refusal::ServerDisabled));
        rules.pvp_raids_enabled = true;
        attacker.pvp.pvp_opt_in = false;
        assert_eq!(eligibility(request(&rules, &attacker, &defender, 0)), Err(Refusal::AttackerOptedOut));
        attacker.pvp.pvp_opt_in = true;
        defender.pvp.pvp_opt_in = false;
        assert_eq!(eligibility(request(&rules, &attacker, &defender, 0)), Err(Refusal::DefenderOptedOut));
    }

    #[test]
    fn offline_grace_allows_recent_logout_and_then_protects_the_colony() {
        let (attacker, mut defender, rules) = camps();
        defender.pvp.last_member_online_at = 10;
        let offline = |now| Eligibility { defender_owner_or_officer_online: false, ..request(&rules, &attacker, &defender, now) };
        assert_eq!(eligibility(offline(10 + 15 * TICKS_PER_MINUTE)), Ok(()));
        assert_eq!(eligibility(offline(11 + 15 * TICKS_PER_MINUTE)), Err(Refusal::DefenderOffline));
    }

    #[test]
    fn attacker_and_target_cooldowns_have_distinct_refusals() {
        let (mut attacker, mut defender, rules) = camps();
        attacker.pvp.last_launched_raid_at = Some(100);
        assert_eq!(eligibility(request(&rules, &attacker, &defender, 101)), Err(Refusal::AttackerCooldown));
        attacker.pvp.last_launched_raid_at = None;
        defender.pvp.last_raided_at = Some(100);
        assert_eq!(eligibility(request(&rules, &attacker, &defender, 101)), Err(Refusal::DefenderCooldown));
    }

    #[test]
    fn ownership_alliances_and_active_raids_refuse_the_target() {
        let (mut attacker, mut defender, rules) = camps();
        defender.owner = attacker.owner;
        assert_eq!(eligibility(request(&rules, &attacker, &defender, 0)), Err(Refusal::SameOwner));
        defender.owner = 2;
        let allied = Eligibility { allied: true, ..request(&rules, &attacker, &defender, 0) };
        assert_eq!(eligibility(allied), Err(Refusal::Allied));
        let pact = Eligibility { pact: true, ..request(&rules, &attacker, &defender, 0) };
        assert_eq!(eligibility(pact), Err(Refusal::Pact));
        let active = Eligibility { defender_has_active_raid: true, ..request(&rules, &attacker, &defender, 0) };
        assert_eq!(eligibility(active), Err(Refusal::DefenderAlreadyRaided));
    }

    #[test]
    fn opt_in_is_saved_and_cannot_be_disabled_during_raid_or_grace() {
        let rules = Rules::default();
        let mut state = ColonyPvpState::default();
        assert!(!state.pvp_opt_in);
        state.set_opt_in(true, 100, false, &rules).unwrap();
        assert_eq!(state.set_opt_in(false, 100 + 1, true, &rules), Err(Refusal::OptInLockedDuringRaid));
        assert_eq!(state.set_opt_in(false, 100 + 1, false, &rules), Err(Refusal::OptInGraceActive));
        state.set_opt_in(false, 100 + 15 * TICKS_PER_MINUTE, false, &rules).unwrap();
        assert!(!state.pvp_opt_in);
        let camp = Camp::new(1, "Legacy", [0, 64, 0]);
        let mut json = serde_json::to_value(camp).unwrap();
        json.as_object_mut().unwrap().remove("pvp");
        let restored: Camp = serde_json::from_value(json).unwrap();
        assert_eq!(restored.pvp, ColonyPvpState::default());
    }
}
