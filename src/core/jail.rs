//! The prison at work (RC1): the camp's side of `prison.rs`' rules. Prisoners are colonist entities
//! flagged `prisoner` (they wear the uniform, stay in their cell and do no work); a warden talks to
//! them and brings food, a colonist carries a downed raider to a free cot, and an escape sends
//! prisoners out through the doors. Everything here runs from `Camp::tick` (`jail_tick`) over the
//! `World` trait, so it is unit-tested with the mock.

use super::camp::{Camp, Colonist, TaskKind, block_of, is_weapon};
use super::jobs::JobKey;
use super::people::Trait;
use super::prison::{self, Kind, Order, Outcome, Prisoner};
use super::thoughts::{DAY, DEFAULT_MULT, ThoughtDef};
use super::{BlockView, ColonistId, Face, Line, Pos, Slot, Vec3, Work, World, dist2, short};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// How often the camp looks for downed raiders (ticks).
const SCAN_EVERY: u64 = 40;
/// A carry, talk or feeding round that takes longer than this is given up.
const DUTY_TIMEOUT: u64 = 2_400;
/// Within this (squared) a colonist reaches a prisoner, a trough or a cot.
const NEAR2: f64 = 3.0 * 3.0;
/// Whether a recruited ex-prisoner gets "Was imprisoned" too [unsourced: the wiki names the released
/// colonist; applied to recruits as well].
pub const IMPRISONED_ON_RECRUIT: bool = true;
/// A prisoner at this share of its health or more counts as healthy for a release.
const HEALTHY: f32 = 0.9;
/// Damage of the blow a guest lands on its arrester when the arrest fails (2 hearts).
const GUEST_BLOW: f32 = 4.0;
/// How long a guest that fought off an arrest counts as guilty (a day).
const GUILTY_FOR: u64 = prison::DAY as u64;

// ---- prison thoughts (values raw, shown x2; colony-sim wiki "Prisoner" and /Thoughts)
const fn def(key: &'static str, lang: &'static str, en: &'static str, raw: i32, days: u64, stack_limit: u8, stack_mult: f32, nullified_by: &'static [Trait]) -> ThoughtDef {
    ThoughtDef { key, lang, en, raw, span: days * DAY, stack_limit, stack_mult, nullified_by }
}
/// Everyone but a psychopath minds an executed guilty prisoner.
pub const EXECUTED_GUILTY: ThoughtDef = def("executed_guilty", "thought.foundry_settlements.executed_guilty", "Executed a guilty prisoner", -2, 6, 1, DEFAULT_MULT, &[Trait::Psychopath]);
pub const EXECUTED_INNOCENT: ThoughtDef = def("executed_innocent", "thought.foundry_settlements.executed_innocent", "Executed an innocent prisoner", -5, 6, 1, DEFAULT_MULT, &[]);
pub const COLONIST_EXECUTED: ThoughtDef = def("colonist_executed", "thought.foundry_settlements.colonist_executed", "Colonist executed", -5, 6, 1, DEFAULT_MULT, &[]);
pub const PRISONER_SOLD: ThoughtDef = def("prisoner_sold", "thought.foundry_settlements.prisoner_sold", "Prisoner sold", -3, 4, 1, DEFAULT_MULT, &[]);
pub const PRISONER_RELEASED: ThoughtDef = def("prisoner_released", "thought.foundry_settlements.prisoner_released", "Released a prisoner", 2, 6, 1, DEFAULT_MULT, &[]);
pub const WAS_IMPRISONED: ThoughtDef = def("was_imprisoned", "thought.foundry_settlements.was_imprisoned", "Was imprisoned", -6, 12, 1, DEFAULT_MULT, &[]);
pub const COLONIST_ESCAPED: ThoughtDef = def("colonist_prisoner_escaped", "thought.foundry_settlements.colonist_prisoner_escaped", "Colonist prisoner escaped", -4, 6, 5, 0.75, &[]);
pub const TRAVELER_ARRESTED: ThoughtDef = def("traveler_arrested", "thought.foundry_settlements.traveler_arrested", "Traveler arrested", -12, 10, 5, 1.0, &[]);
/// Every def of this lane, for `thoughts::KNOWN`.
pub const DEFS: [&ThoughtDef; 8] = [&EXECUTED_GUILTY, &EXECUTED_INNOCENT, &COLONIST_EXECUTED, &PRISONER_SOLD, &PRISONER_RELEASED, &WAS_IMPRISONED, &COLONIST_ESCAPED, &TRAVELER_ARRESTED];
/// A carrier whose captive cannot be locked up tries again this often (ticks).
const RETRY_EVERY: u64 = 200;

/// Where a prison's parts are in the world.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldCell {
    pub cot: Pos,
    pub foot: Option<Pos>,
    pub trough: Option<Pos>,
    pub door: Option<Pos>,
    /// The warden's desk of this prison.
    pub desk: Pos,
}

impl WorldCell {
    pub fn has_cot(&self, pos: Pos) -> bool {
        self.cot == pos || self.foot == Some(pos)
    }
}

fn cot_part_at(w: &dyn World, p: Pos) -> Option<(String, String)> {
    let (id, props) = w.full_state(p)?;
    if id != prison::PRISONER_COT {
        return None;
    }
    let get = |key: &str| props.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    Some((get("part")?, get("facing")?))
}

/// A saved 1x1 cot loads as a lone foot half, which the next neighbour update would delete: rebuild it as 1x2.
pub(crate) fn mend_cots(w: &mut dyn World, cells: &[WorldCell]) {
    for c in cells {
        let (Some(foot), Some((part, facing))) = (c.foot, cot_part_at(w, c.cot)) else { continue };
        let (dx, dz) = match facing.as_str() {
            "north" => (0, -1),
            "south" => (0, 1),
            "west" => (-1, 0),
            _ => (1, 0),
        };
        if part != "foot" || cot_part_at(w, [c.cot[0] + dx, c.cot[1], c.cot[2] + dz]).is_some_and(|(other, _)| other == "head") {
            continue;
        }
        let facing = match (c.cot[0] - foot[0], c.cot[2] - foot[2]) {
            (1, 0) => "east",
            (-1, 0) => "west",
            (0, 1) => "south",
            _ => "north",
        };
        let state = |part: &str| [("facing".to_owned(), facing.to_owned()), ("part".to_owned(), part.to_owned())];
        if matches!(w.block(foot), BlockView::Air) {
            w.restore_block(foot, prison::PRISONER_COT, &state("foot"));
        }
        w.restore_block(c.cot, prison::PRISONER_COT, &state("head"));
    }
}

/// Converts a lone saved 1x1 cot outside built prisons into 1x2 when its partner cell is free, or drops it.
pub(crate) fn mend_lone_cots(w: &mut dyn World, positions: &[Pos]) {
    for &pos in positions {
        let Some((part, facing)) = cot_part_at(w, pos) else { continue };
        let turn = match facing.as_str() {
            "south" => 0,
            "west" => 1,
            "north" => 2,
            _ => 3,
        };
        let Some((head_from_foot, _, _)) = super::blueprint::second_half(prison::PRISONER_COT, pos, Some(turn)) else { continue };
        let (other, missing_part) = match part.as_str() {
            "foot" => (head_from_foot, "head"),
            "head" => ([2 * pos[0] - head_from_foot[0], pos[1], 2 * pos[2] - head_from_foot[2]], "foot"),
            _ => continue,
        };
        if cot_part_at(w, other).is_some_and(|(p, _)| p == missing_part) {
            continue;
        }
        match w.block(other) {
            BlockView::Air => {
                let state = [("facing".to_owned(), facing), ("part".to_owned(), missing_part.to_owned())];
                w.restore_block(other, prison::PRISONER_COT, &state);
            }
            BlockView::Unloaded => {}
            BlockView::Block { .. } => {
                if w.clear_block(pos, prison::PRISONER_COT).is_ok() {
                    w.drop_item(pos, prison::PRISONER_COT);
                }
            }
        }
    }
}

/// What a warden or carrier is doing for the prison; it takes them off the job board until done.
#[derive(Clone, Debug, PartialEq)]
pub enum Duty {
    /// Fetch the downed creature with this handle, then carry it to `cot`.
    Carry { target: u64, kind: Kind, cot: Pos, picked: bool, since: u64, next_try: u64 },
    /// Talk down a prisoner's resistance.
    Talk { prisoner: ColonistId, since: u64 },
    /// Bring a prisoner a meal from the stockpile.
    Feed { prisoner: ColonistId, item: Option<String>, since: u64 },
    /// RC3: carry a downed crash survivor to a bed or a cell (`events.rs`).
    Rescue { guest: u128, since: u64 },
    /// A handler tames a wild person (`wild.rs`).
    Tame { guest: u128, since: u64 },
    /// Walking back out of the cell with this cot, after a talk or a meal: a colonist cannot open the
    /// iron door, so it stays open until they are clear of it (the prisoner is held meanwhile).
    Out { cot: Pos, since: u64 },
}

impl Duty {
    /// Its clocks, for a settlement whose time stood still.
    pub(super) fn stamps(&mut self) -> impl Iterator<Item = &mut u64> {
        let (since, next_try) = match self {
            Duty::Carry { since, next_try, .. } => (since, Some(next_try)),
            Duty::Talk { since, .. } | Duty::Feed { since, .. } | Duty::Rescue { since, .. } | Duty::Tame { since, .. } | Duty::Out { since, .. } => (since, None),
        };
        [since].into_iter().chain(next_try)
    }
}

/// How far (blocks) past the door's plane, on the cot's side, a colonist counts as inside the cell.
const INSIDE_T: f64 = 0.3;
/// How far outside the door's plane a warden must be before the door shuts again.
const OUTSIDE_T: f64 = -1.0;
/// A prisoner is held where it stands from this depth on; nearer the door it is put back on the cot.
const HOLD_DEPTH: f64 = 2.0;
/// How far (blocks) a held prisoner may drift before it is put back.
const HOLD_SLACK: f64 = 0.15;

/// The axis (0 x, 2 z) a cell's door is walked through, the direction of the cot on it, and the door.
fn door_axis(cell: &WorldCell) -> Option<(usize, f64, Pos)> {
    let d = cell.door?;
    let axis = if (cell.cot[0] - d[0]).abs() > (cell.cot[2] - d[2]).abs() { 0 } else { 2 };
    Some((axis, if cell.cot[axis] >= d[axis] { 1.0 } else { -1.0 }, d))
}

/// Depth (blocks) of `pos` past a cell's door, straight through the wall: positive on the cot's side,
/// negative outside. None for a cell without a door.
pub fn door_side(pos: [f64; 3], cell: &WorldCell) -> Option<f64> {
    let (axis, sign, d) = door_axis(cell)?;
    Some((pos[axis] - (f64::from(d[axis]) + 0.5)) * sign)
}

/// Whether `pos` is in the cell, at least `depth` blocks past its door.
pub fn within(pos: [f64; 3], cell: &WorldCell, depth: f64) -> bool {
    let (Some((axis, _, d)), Some(t)) = (door_axis(cell), door_side(pos, cell)) else { return false };
    let side = 2 - axis;
    let across = [Some(d), Some(cell.cot), cell.trough].into_iter().flatten().map(|p| p[side]);
    let (lo, hi) = across.fold((i32::MAX, i32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let back = f64::from((cell.cot[axis] - d[axis]).abs()) + 1.0;
    t > depth && t < back && pos[side] > f64::from(lo) - 0.1 && pos[side] < f64::from(hi) + 1.1 && (pos[1] - f64::from(d[1])).abs() < 2.0
}

/// The block just outside a cell's door, on the far side from the cot.
fn outside_door(cell: &WorldCell) -> Option<Pos> {
    let d = cell.door?;
    let (vx, vz) = (f64::from(cell.cot[0] - d[0]), f64::from(cell.cot[2] - d[2]));
    let len = (vx * vx + vz * vz).sqrt().max(0.1);
    Some([d[0] - (vx / len * 2.0).round() as i32, d[1], d[2] - (vz / len * 2.0).round() as i32])
}

/// A captive that has left the world and is on its way to a cot: written before `World::capture` so
/// the captive and its record are never apart. Saved; the carrier's `Duty` is not.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transit {
    pub carrier: ColonistId,
    pub kind: Kind,
    #[serde(default)]
    pub faction: Option<u8>,
    pub cot: Pos,
    pub since: u64,
    /// KIDNAP K10: captive record id when the captured raider is a turned colonist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turned_record: Option<u32>,
}

/// The prison's saved state (B-3).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct JailSave {
    #[serde(default)]
    pub transit: Vec<Transit>,
    #[serde(default)]
    pub plot: Option<u64>,
}

impl JailSave {
    pub fn is_empty(&self) -> bool {
        self.transit.is_empty() && self.plot.is_none()
    }
}

/// What happened in the prison this tick, for the camp's other systems (thoughts, factions, raids).
/// Cleared at the start of the next `jail_tick`.
#[derive(Clone, Debug, PartialEq)]
pub enum JailEvent {
    Captured { kind: Kind, faction: Option<u8> },
    Released { id: ColonistId, kind: Kind, faction: Option<u8>, healthy: bool, was_colonist: bool },
    Executed { id: ColonistId, kind: Kind, guilty: bool },
    Escaped { id: ColonistId, kind: Kind },
    Sold { kind: Kind },
    Recruited { id: ColonistId, by: Option<ColonistId> },
    Lost,
}

/// A prisoner on its way out: released (walks out) or escaped (opens doors, grabs a weapon, runs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Leave {
    pub to: Pos,
    pub escape: bool,
    pub armed: bool,
    pub since: u64,
}

/// The prison's runtime state (not saved: a restart restarts the clocks).
#[derive(Clone, Debug, Default)]
pub struct JailRt {
    /// When each escapee may strike again.
    pub strike_at: HashMap<ColonistId, u64>,
    /// Downed creatures a colonist is coming for: nobody finishes them off.
    pub spared: HashSet<u64>,
    /// Ticks the prisoners have been without a warden on duty.
    pub idle: u32,
    /// Cell doors the warden's rounds opened (and shut again when the round is over).
    pub opened: HashSet<Pos>,
    pub last_scan: Option<u64>,
    /// Lines for the camp's leader and members (the adapter tells them and empties this).
    pub notes: Vec<Line>,
    /// What happened this tick (read by other lanes; cleared at the next `jail_tick`).
    pub events: Vec<JailEvent>,
    /// When a carrier last said it holds a captive with no free cell (once a day).
    pub waiting_said: Option<u64>,
    /// Earliest tick an orphaned transit is tried again.
    pub orphan_next: u64,
    /// Guests that fought off an arrest: guilty until this tick.
    pub angry_guests: HashMap<u128, u64>,
    /// `/foundry arrest <name>` requests, answered at the next `jail_tick` (the command has no world).
    pub arrests: Vec<String>,
    /// Cell doors held open for an arrested colonist walking in: closed when they reach the cot.
    pub admit: HashMap<ColonistId, Pos>,
    /// Prisoners held where they are while their cell door is open for a round, and the spot.
    pub held: HashMap<ColonistId, Vec3>,
}

/// What an arrest came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Arrest {
    /// Locked in a cell (its colonist id).
    Jailed(ColonistId),
    /// The target fought back: guilty for a day; a colonist goes berserk.
    Failed { berserk: bool },
    /// No free cell, no such target, or the arrester cannot.
    Refused(Line),
}

/// Foods a warden brings, best first.
const MEALS: [&str; 9] = [
    "minecraft:cooked_beef",
    "minecraft:cooked_porkchop",
    "minecraft:cooked_chicken",
    "minecraft:cooked_mutton",
    super::infest::HIVE_JELLY,
    "minecraft:bread",
    "minecraft:baked_potato",
    "minecraft:carrot",
    "minecraft:apple",
];

fn is_warden(c: &super::camp::Colonist) -> bool {
    c.prisoner.is_none() && (c.hired == Some(Work::Warden) || c.priorities.get(Work::Warden).is_some())
}

impl Camp {
    /// The warden talking to the prisoner (else any warden) earns the recruit for their titles.
    pub(crate) fn credit_recruiter(&mut self, prisoner: ColonistId, now: u64) {
        let talker = self.colonists.iter().position(|c| matches!(c.duty, Some(Duty::Talk { prisoner: p, .. }) if p == prisoner));
        if let Some(j) = talker.or_else(|| self.colonists.iter().position(is_warden)) {
            self.colonists[j].title_progress.record("prisoners_recruited", 1, now / 24_000);
        }
    }

    /// Whether nobody hits this creature any more: a raider that is downed (or already being fetched)
    /// while the prison has a free cot is taken alive.
    pub fn sparing(&self, w: &dyn World, t: &super::Creature) -> bool {
        if self.rt.jail.spared.contains(&t.handle) {
            return true;
        }
        // Stateless, so a restart does not expose a downed raider to the guards.
        Kind::of_entity(&t.kind).is_some() && w.downed(t.handle) && (self.free_cot(&self.jail_cells()).is_some() || !self.jail_save.transit.is_empty())
    }

    /// Whether colonist `i` is taken by the prison (a prisoner, or on a warden's or carrier's duty).
    pub fn jail_busy(&self, i: usize) -> bool {
        let c = &self.colonists[i];
        c.prisoner.is_some() || c.duty.is_some()
    }

    /// Every cell of the camp's finished prisons, in world positions.
    pub fn jail_cells(&self) -> Vec<WorldCell> {
        let mut out = Vec::new();
        for wp in self.workplaces.iter().filter(|w| w.work == Work::Warden) {
            let Some(order) = self.orders.iter().filter(|o| o.done && o.origin == wp.origin).next_back() else { continue };
            for cell in prison::cells(&order.blueprint) {
                out.push(WorldCell { cot: order.at(cell.cot), foot: cell.foot.map(|p| order.at(p)), trough: cell.trough.map(|p| order.at(p)), door: cell.door.map(|p| order.at(p)), desk: wp.station });
            }
        }
        out
    }

    /// The prisoners, by colonist index.
    pub fn prisoners(&self) -> Vec<usize> {
        (0..self.colonists.len()).filter(|&i| self.colonists[i].prisoner.is_some()).collect()
    }

    /// The first cot no prisoner holds and no carrier is bringing someone to.
    pub fn free_cot(&self, cells: &[WorldCell]) -> Option<Pos> {
        let held: Vec<Pos> = self
            .colonists
            .iter()
            .filter_map(|c| c.prisoner.as_ref().map(|p| p.cot).or(match &c.duty {
                Some(Duty::Carry { cot, .. }) => Some(*cot),
                _ => None,
            }))
            .collect();
        let mut held = held;
        held.extend(self.jail_save.transit.iter().map(|t| t.cot));
        let cots: Vec<Pos> = cells.iter().map(|c| c.cot).collect();
        prison::free_cot(&cots, &held)
    }

    /// The prisoner a command word names. A command word holds no space, so "Pillager 7" is typed
    /// `Pillager_7` (underscores read as spaces) or just `7` (the number at the end of a prisoner's
    /// name); an exact name, one-word names included, works as before.
    pub fn find_prisoner(&self, key: &str) -> Option<ColonistId> {
        let spaced = key.replace('_', " ");
        let pris = || self.colonists.iter().filter(|c| c.prisoner.is_some());
        pris()
            .find(|c| c.name.eq_ignore_ascii_case(key) || c.name.eq_ignore_ascii_case(&spaced))
            .or_else(|| {
                let n: u32 = key.parse().ok()?;
                pris().find(|c| c.name.rsplit(' ').next().and_then(|t| t.parse::<u32>().ok()) == Some(n))
            })
            .map(|c| c.id)
    }

    /// The warden's order for a prisoner. False when there is no such prisoner.
    pub fn set_prisoner_order(&mut self, id: ColonistId, order: Order) -> bool {
        if self.pvp.holds(id) {
            return false;
        }
        match self.index(id).and_then(|i| self.colonists[i].prisoner.as_mut()) {
            Some(p) => {
                p.order = order;
                true
            }
            None => false,
        }
    }

    /// Registers a captive the adapter put in a cell (`World::jail` made its entity).
    pub fn add_prisoner(&mut self, uuid: u128, name: &str, kind: Kind, cot: Pos, now: u64) -> ColonistId {
        self.add_prisoner_of(uuid, name, kind, None, cot, now)
    }

    /// [`add_prisoner`](Self::add_prisoner) for a member of `faction` (B-8/B-9 callers; None: the
    /// kind's default). Capturing a member of a faction that is not hostile angers it.
    pub fn add_prisoner_of(&mut self, uuid: u128, name: &str, kind: Kind, faction: Option<u8>, cot: Pos, now: u64) -> ColonistId {
        let id = self.enlist(uuid, name, now);
        let seed = uuid as u64 ^ (uuid >> 64) as u64;
        if let Some(cap) = prison::capture_of(seed, id.0 as u64, kind, faction, true, false, Some(cot)) {
            if cap.angers_faction {
                self.anger_faction(cap.faction.unwrap_or(kind.default_faction()), now);
            }
            if let Some(i) = self.index(id) {
                self.colonists[i].prisoner = Some(cap.prisoner);
                self.colonists[i].medicine_follows = true;
                self.colonists[i].status = line!("status.foundry_settlements.prisoner", "Prisoner");
            }
        }
        id
    }

    /// A captive of no faction (a wanderer): nobody is angered.
    pub fn add_stranger(&mut self, uuid: u128, name: &str, cot: Pos, now: u64) -> ColonistId {
        let id = self.enlist(uuid, name, now);
        let seed = uuid as u64 ^ (uuid >> 64) as u64;
        if let (Some(cap), Some(i)) = (prison::capture_of(seed, id.0 as u64, Kind::Innocent, None, true, false, Some(cot)), self.index(id)) {
            self.colonists[i].prisoner = Some(prison::Prisoner { factionless: true, ..cap.prisoner });
            self.colonists[i].medicine_follows = true;
            self.colonists[i].status = line!("status.foundry_settlements.prisoner", "Prisoner");
        }
        id
    }

    /// A guest locked up: a member of its faction (which minds), or a stranger. They stay who their card showed.
    pub(crate) fn add_guest_prisoner(&mut self, uuid: u128, guest: &super::events::Guest, faction: Option<u8>, cot: Pos, now: u64) -> ColonistId {
        let id = match faction {
            Some(f) => self.add_prisoner_of(uuid, &guest.name, Kind::Innocent, Some(f), cot, now),
            None => self.add_stranger(uuid, &guest.name, cot, now),
        };
        if let Some(i) = self.index(id) {
            self.colonists[i].begin_as_guest(guest.uuid, guest.role.offers());
            self.bring_conditions(i);
        }
        id
    }

    /// Capture or arrest of a non-hostile faction's member: goodwill drops to at most -76, which
    /// makes it hostile; the colony hears of it (once, when it was not hostile before).
    fn anger_faction(&mut self, faction: u8, now: u64) {
        let Some(f) = self.factions.get(faction) else { return };
        if f.locked() {
            return;
        }
        let (name, was_hostile) = (f.name.clone(), f.status == super::factions::Status::Hostile);
        self.factions.arrest(faction, now);
        if !was_hostile {
            self.rt.jail.notes.push(line!("message.foundry_settlements.faction_angered", "%s is furious that one of theirs was taken.", name));
        }
    }

    /// Everybody in the camp (no prisoner) gets a thought, unless a trait of theirs nullifies it.
    pub(super) fn thought_all(&mut self, def: &ThoughtDef, now: u64) {
        for c in self.colonists.iter_mut().filter(|c| c.prisoner.is_none()) {
            let traits = c.traits.clone();
            c.thoughts.add(def, now, &traits);
        }
    }

    /// The colonist `id` itself (a released colonist or an ex-prisoner) gets a thought.
    fn thought_one(&mut self, id: ColonistId, def: &ThoughtDef, now: u64) {
        if let Some(i) = self.index(id) {
            let traits = self.colonists[i].traits.clone();
            self.colonists[i].thoughts.add(def, now, &traits);
        }
    }

    /// One tick of the prison: captures, prisoners' needs and orders, the warden's rounds, escapes.
    pub fn jail_tick(&mut self, w: &mut dyn World, now: u64, dt: u32) {
        self.rt.jail.events.clear();
        self.jail_arrests(w, now);
        let cells = self.jail_cells();
        mend_cots(w, &cells);
        let room_cots: Vec<Pos> = self.rt.rooms.rooms.iter().flat_map(|r| r.cots.iter().copied()).collect();
        mend_lone_cots(w, &room_cots);
        self.plot_step(w, now, &cells);
        if cells.is_empty() && self.jail_save.transit.is_empty() && !self.colonists.iter().any(|c| c.prisoner.is_some() || c.duty.is_some()) {
            self.rt.jail.spared.clear();
            return;
        }
        let dt = dt.max(1);
        self.jail_transits(w, now, &cells);
        self.jail_scan(w, now, &cells);
        self.jail_prisoners(w, now, dt, &cells);
        self.jail_duties(w, now, &cells);
        self.jail_leavers(w, now);
    }

    /// Looks for a downed raider and sends the nearest free colonist to carry it to a free cot.
    fn jail_scan(&mut self, w: &dyn World, now: u64, cells: &[WorldCell]) {
        if self.rt.jail.last_scan.is_some_and(|t| now >= t && now < t + SCAN_EVERY) {
            return;
        }
        self.rt.jail.last_scan = Some(now);
        let threats = self.rt.threats.clone();
        self.rt.jail.spared.retain(|h| threats.iter().any(|t| t.handle == *h));
        let Some(cot) = self.free_cot(cells) else { return };
        for t in &threats {
            let Some(kind) = Kind::of_entity(&t.kind) else { continue };
            if self.rt.jail.spared.contains(&t.handle) || !w.downed(t.handle) {
                continue;
            }
            let at = block_of(t.pos);
            let pick = (0..self.colonists.len())
                .filter(|&i| {
                    let c = &self.colonists[i];
                    c.prisoner.is_none() && c.duty.is_none() && c.leaving.is_none() && !c.asleep && !c.sick && !c.drafted
                })
                .filter_map(|i| Some((i, dist2(w.colonist_pos(self.colonists[i].id)?, at))))
                .filter(|(_, d)| *d < 40.0 * 40.0)
                .min_by(|a, b| (!self.colonists[a.0].guards(), a.1).partial_cmp(&(!self.colonists[b.0].guards(), b.1)).unwrap_or(std::cmp::Ordering::Equal));
            let Some((i, _)) = pick else { continue };
            self.abort(i);
            self.rt.jail.spared.insert(t.handle);
            self.colonists[i].duty = Some(Duty::Carry { target: t.handle, kind, cot, picked: false, since: now, next_try: 0 });
            self.colonists[i].status = line!("status.foundry_settlements.capturing", "Taking a downed %s to the prison", short(&t.kind));
            return;
        }
    }

    /// Prisoners' hunger, mood, break timers and orders.
    fn jail_prisoners(&mut self, w: &mut dyn World, now: u64, dt: u32, cells: &[WorldCell]) {
        let ids: Vec<ColonistId> = self.prisoners().into_iter().map(|i| self.colonists[i].id).collect();
        let on_duty = self.colonists.iter().any(|c| is_warden(c) && !c.asleep && !c.sick && w.colonist_pos(c.id).is_some());
        self.rt.jail.idle = if ids.is_empty() || on_duty { 0 } else { self.rt.jail.idle.saturating_add(dt) };
        let mass = prison::flee(self.rt.jail.idle);
        let size = self.colonists.iter().filter(|c| c.prisoner.is_none()).count() as u32;
        let mut talker_busy = self.colonists.iter().any(|c| matches!(c.duty, Some(Duty::Talk { .. } | Duty::Feed { .. } | Duty::Out { .. })));
        for id in ids {
            let Some(i) = self.index(id) else { continue };
            if self.colonists[i].leaving.is_some() {
                continue;
            }
            let Some(mut p) = self.colonists[i].prisoner.clone() else { continue };
            let cell = cells.iter().find(|c| c.cot == p.cot);
            let iron = cell.and_then(|c| c.door).is_some_and(|d| w.block(d).id() == Some(prison::CELL_DOOR));
            prison::hunger_tick(&mut p, dt);
            let decor = self.cell_decor(p.cot);
            // The cell's light, read above the cot; the mock and unloaded chunks answer lit.
            let lit = w.light_level([p.cot[0], p.cot[1] + 1, p.cot[2]]).is_none_or(|l| l >= prison::CELL_LIT_MIN);
            self.colonists[i].mood = (prison::cell_mood(lit, decor, p.food) + self.colonists[i].mind.mood_effect(now) + self.colonists[i].thoughts.total(now, &self.colonists[i].traits)).clamp(-100, 100);
            p.mood = self.colonists[i].mood;
            // MB1: a prisoner can break too; that speeds the break-out timer up.
            self.prisoner_mind(i, &mut p, now);
            // A prisoner stays in its cell (one held for an open door does not move at all).
            if let Some(pos) = w.colonist_pos(id).filter(|_| !self.rt.jail.held.contains_key(&id)) {
                if dist2(pos, p.cot) > 6.0 * 6.0 {
                    if self.colonists[i].asleep {
                        let _ = w.sleep(id, None);
                        self.colonists[i].asleep = false;
                    }
                    w.walk_to(id, p.cot, 0.8);
                } else if let Some(door) = self.rt.jail.admit.get(&id).copied() {
                    if dist2(pos, p.cot) <= NEAR2 {
                        // The arrested colonist is in: the door shuts behind them.
                        w.set_door(door, false);
                        w.set_door([door[0], door[1] + 1, door[2]], false);
                        self.rt.jail.admit.remove(&id);
                    }
                } else if !self.rt.downed.contains(&id) && !self.colonists[i].sick {
                    if w.is_night() {
                        if !self.colonists[i].asleep && w.sleep(id, Some(p.cot)).is_ok() {
                            self.colonists[i].asleep = true;
                        }
                    } else if self.colonists[i].asleep {
                        let _ = w.sleep(id, None);
                        self.colonists[i].asleep = false;
                    }
                }
            }
            // Another colony's captive waits for its ransom: no orders, no escape.
            let ransom_hold = self.pvp.holds(id);
            let breaks = !ransom_hold && prison::break_tick(&mut p, dt, on_duty, iron);
            let seed = now ^ u64::from(self.owner as u32);
            // A prisoner nobody can see (carried, unloaded) cannot walk out.
            if ((mass && !ransom_hold) || breaks) && w.colonist_pos(id).is_some() {
                self.colonists[i].prisoner = Some(p);
                self.begin_escape(w, id, seed, now, cells);
                continue;
            }
            match if ransom_hold { Outcome::Pending } else { prison::resolve(&p, seed, size, &self.factions, now) } {
                Outcome::Pending => {}
                Outcome::Recruited => {
                    self.recruit_prisoner(w, i, &p, now);
                    continue;
                }
                Outcome::Refused => {
                    // Not this time: the warden keeps talking.
                    p.resistance = 1.0;
                }
                Outcome::Released { faction, goodwill: _ } => {
                    let name = self.colonists[i].name.clone();
                    // Only a healthy prisoner earns the faction's thanks and the colony's relief.
                    let healthy = w.health(id).is_none_or(|(h, m)| m <= 0.0 || h >= m * HEALTHY);
                    let gained = match faction {
                        Some(f) if healthy => self.factions.release(f, now) as i32,
                        _ => 0,
                    };
                    self.rt.jail.events.push(JailEvent::Released { id, kind: p.kind, faction, healthy, was_colonist: p.was_colonist });
                    if healthy {
                        self.thought_all(&PRISONER_RELEASED, now);
                    }
                    if p.was_colonist {
                        // An arrested colonist is let out of the cell and is one of the camp again.
                        self.colonists[i].prisoner = None;
                        self.colonists[i].status = super::camp::idle();
                        self.thought_one(id, &WAS_IMPRISONED, now);
                        w.undress(id);
                        self.rt.jail.notes.push(line!("message.foundry_settlements.colonist_released", "%s was let out of the cell.", name));
                        continue;
                    }
                    self.colonists[i].prisoner = Some(p);
                    self.start_leaving(w, id, false, now, cells);
                    self.rt.jail.notes.push(line!("message.foundry_settlements.prisoner_released", "%s was released (+%s goodwill).", name, gained.to_string()));
                    continue;
                }
                Outcome::Executed { guilty } => {
                    let name = self.colonists[i].name.clone();
                    w.execute(id);
                    self.rt.jail.events.push(JailEvent::Executed { id, kind: p.kind, guilty });
                    self.remove(id);
                    if let Some(f) = p.faction_id().filter(|_| !p.was_colonist) {
                        self.factions.record(f, super::factions::Why::Execution, now);
                    }
                    // The thoughts come from the execution (6 days; B-3 replaced the old two-day guilt).
                    let def = if p.was_colonist { &COLONIST_EXECUTED } else if guilty { &EXECUTED_GUILTY } else { &EXECUTED_INNOCENT };
                    self.thought_all(def, now);
                    self.rt.jail.notes.push(line!("message.foundry_settlements.prisoner_executed", "%s was executed.", name));
                    continue;
                }
            }
            // The warden's rounds: a talk when one is due, a meal when it is hungry.
            if !talker_busy && on_duty && (ransom_hold || !matches!(p.order, Order::Release | Order::Execute)) {
                let want_talk = !ransom_hold && prison::talk_due(&p);
                let want_meal = p.food < 0.6;
                if want_talk || want_meal {
                    if let Some(wi) = (0..self.colonists.len()).find(|&j| {
                        let c = &self.colonists[j];
                        is_warden(c) && c.duty.is_none() && !c.asleep && !c.sick && !c.drafted && !self.off_hours(j, &*w) && w.colonist_pos(c.id).is_some()
                    }) {
                        let duty = if want_talk { Some(Duty::Talk { prisoner: id, since: now }) } else if MEALS.iter().any(|m| self.stock_for(wi, w, m) > 0) {
                            Some(Duty::Feed { prisoner: id, item: None, since: now })
                        } else {
                            None
                        };
                        if let Some(d) = duty {
                            self.abort(wi);
                            self.colonists[wi].status = match &d {
                                Duty::Talk { .. } => line!("status.foundry_settlements.talking_prisoner", "Talking to a prisoner"),
                                _ => line!("status.foundry_settlements.feeding_prisoner", "Bringing a prisoner a meal"),
                            };
                            self.colonists[wi].duty = Some(d);
                            talker_busy = true;
                        }
                    }
                }
            }
            self.colonists[i].prisoner = Some(p);
        }
    }

    /// A prisoner leaves its cell: opens the door, and (an escape) goes for a weapon first.
    pub(super) fn start_leaving(&mut self, w: &mut dyn World, id: ColonistId, escape: bool, now: u64, cells: &[WorldCell]) {
        let Some(i) = self.index(id) else { return };
        let Some(cot) = self.colonists[i].prisoner.as_ref().map(|p| p.cot) else { return };
        if self.pvp.holds(id) {
            return;
        }
        if let Some(door) = cells.iter().find(|c| c.cot == cot).and_then(|c| c.door) {
            w.set_door(door, true);
            w.set_door([door[0], door[1] + 1, door[2]], true);
        }
        // Out of the camp, away from the centre.
        let (dx, dz) = ((cot[0] - self.center[0]) as f64, (cot[2] - self.center[2]) as f64);
        let len = (dx * dx + dz * dz).sqrt().max(1.0);
        let far = f64::from(self.radius + 12);
        let to = [self.center[0] + (dx / len * far) as i32, self.center[1], self.center[2] + (dz / len * far) as i32];
        self.abort(i);
        self.colonists[i].leaving = Some(Leave { to, escape, armed: !escape, since: now });
        self.colonists[i].status = if escape { line!("status.foundry_settlements.escaping", "Escaping") } else { line!("status.foundry_settlements.leaving", "Leaving the camp") };
    }

    /// The warden's and the carriers' rounds.
    fn jail_duties(&mut self, w: &mut dyn World, now: u64, cells: &[WorldCell]) {
        self.jail_stranded(w, now, cells);
        for i in 0..self.colonists.len() {
            let Some(duty) = self.colonists[i].duty.clone() else { continue };
            let id = self.colonists[i].id;
            // Downed, asleep or in a break: the round is over (and the door shuts).
            if matches!(duty, Duty::Talk { .. } | Duty::Feed { .. } | Duty::Out { .. }) && !self.able(&self.colonists[i]) {
                self.colonists[i].duty = None;
                continue;
            }
            let pos = w.colonist_pos(id);
            // Read before the round runs: the prisoner may be gone afterwards.
            let cot = match &duty {
                Duty::Talk { prisoner, .. } | Duty::Feed { prisoner, .. } => self.cot_of(*prisoner),
                _ => None,
            };
            let (done, next) = match duty {
                Duty::Carry { target, kind, cot, picked, since, next_try } => self.carry(w, i, now, (target, kind, cot, picked, since, next_try), cells, pos),
                Duty::Talk { prisoner, since } => self.talk_round(w, i, now, prisoner, since, pos),
                Duty::Feed { prisoner, item, since } => self.feed_round(w, i, now, prisoner, item, since, pos),
                Duty::Rescue { guest, since } => self.rescue_round(w, i, now, guest, since, pos),
                Duty::Tame { guest, since } => self.tame_round(w, i, now, guest, since, pos),
                Duty::Out { cot, since } => self.out_round(w, i, now, cot, since, pos, cells),
            };
            // A round that ends with the warden still inside a cell walks them out first.
            let inside = cot.filter(|cot| done && cells.iter().any(|c| c.cot == *cot && pos.is_some_and(|p| within(p, c, INSIDE_T))));
            let (done, next) = match inside {
                Some(cot) => (false, Some(Duty::Out { cot, since: now })),
                None => (done, next),
            };
            if done {
                self.colonists[i].duty = None;
                self.colonists[i].status = super::camp::idle();
                w.stop(id);
            } else {
                self.colonists[i].duty = next;
            }
        }
        self.round_doors(w, cells);
    }

    /// The cot of a prisoner.
    fn cot_of(&self, prisoner: ColonistId) -> Option<Pos> {
        self.index(prisoner).and_then(|i| self.colonists[i].prisoner.as_ref().map(|p| p.cot))
    }

    /// Whether the colonist is on its feet and in its right mind.
    fn able(&self, c: &Colonist) -> bool {
        !c.asleep && c.mind.active.is_none() && !self.rt.downed.contains(&c.id)
    }

    /// Whether this colonist is tending or carrying someone who lies in the cell.
    fn medic_in(&self, w: &dyn World, c: &Colonist, cell: &WorldCell) -> Option<bool> {
        let Some(TaskKind::Job(JobKey::Rescue { patient } | JobKey::Treat { patient })) = c.task.as_ref().map(|t| &t.kind) else { return None };
        Some(w.colonist_pos(ColonistId(*patient)).is_some_and(|p| within(p, cell, INSIDE_T)))
    }

    /// A colonist left in a held cell with nothing to do there (the camp was reloaded mid-round, or
    /// they recovered from being downed in it) walks out: it cannot open the iron door itself.
    fn jail_stranded(&mut self, w: &mut dyn World, now: u64, cells: &[WorldCell]) {
        if !self.colonists.iter().any(|c| c.prisoner.is_some()) {
            return;
        }
        for i in 0..self.colonists.len() {
            let c = &self.colonists[i];
            if c.duty.is_some() || c.prisoner.is_some() || c.leaving.is_some() || !self.able(c) {
                continue;
            }
            let Some(pos) = w.colonist_pos(c.id) else { continue };
            let held = |cot: Pos| self.colonists.iter().any(|p| p.leaving.is_none() && p.prisoner.as_ref().is_some_and(|p| p.cot == cot));
            let Some(cell) = cells.iter().find(|cell| within(pos, cell, INSIDE_T) && held(cell.cot)) else { continue };
            if self.medic_in(w, c, cell) == Some(true) {
                continue;
            }
            let cot = cell.cot;
            self.abort(i);
            self.colonists[i].duty = Some(Duty::Out { cot, since: now });
            self.colonists[i].status = line!("status.foundry_settlements.leaving_cell", "Leaving the cell");
        }
    }

    /// Whether this colonist has to go through the cell's door now.
    fn needs_door(&self, w: &dyn World, c: &Colonist, cell: &WorldCell, door: Pos) -> bool {
        // Only a round, or a medic's job, goes through a cell door (checked first: this runs per tick).
        let medic = matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::Rescue { .. } | JobKey::Treat { .. })));
        if (c.duty.is_none() && !medic) || c.prisoner.is_some() || c.leaving.is_some() || !self.able(c) {
            return false;
        }
        let Some(pos) = w.colonist_pos(c.id) else { return false };
        // Open as they come near, not for the whole walk.
        let near = dist2(pos, door) < 6.0 * 6.0;
        match &c.duty {
            Some(Duty::Talk { prisoner, .. } | Duty::Feed { prisoner, .. }) => near && self.cot_of(*prisoner) == Some(cell.cot),
            Some(Duty::Out { cot, .. }) => *cot == cell.cot,
            Some(_) => false,
            None => self.medic_in(w, c, cell).is_some_and(|patient_in| within(pos, cell, INSIDE_T) || (near && patient_in)),
        }
    }

    /// Holds the cell's prisoner still, well inside. False if the door must not open: the prisoner
    /// is still walking in, or cannot be seen (and so cannot be held).
    fn hold_prisoner(&self, w: &mut dyn World, cell: &WorldCell, held: &mut HashMap<ColonistId, Vec3>) -> bool {
        for c in self.colonists.iter().filter(|c| c.leaving.is_none() && c.prisoner.as_ref().is_some_and(|p| p.cot == cell.cot)) {
            if self.rt.jail.admit.contains_key(&c.id) {
                return false;
            }
            let Some(pos) = w.colonist_pos(c.id) else { return false };
            let spot = match self.rt.jail.held.get(&c.id).copied() {
                Some(spot) => {
                    if (pos[0] - spot[0]).hypot(pos[2] - spot[2]) > HOLD_SLACK {
                        w.place_colonist(c.id, spot);
                    }
                    spot
                }
                None => {
                    let cot = [f64::from(cell.cot[0]) + 0.5, f64::from(cell.cot[1]) + 0.6, f64::from(cell.cot[2]) + 0.5];
                    let spot = if within(pos, cell, HOLD_DEPTH) { pos } else { cot };
                    // Also drops whatever path it was walking.
                    w.place_colonist(c.id, spot);
                    spot
                }
            };
            held.insert(c.id, spot);
        }
        true
    }

    /// A cell's iron door is shut to a colonist (only a player's lever or the camp opens it). The camp
    /// opens it for a warden's round (or for someone tending or carrying whoever lies in the cell) with
    /// the prisoner held still, and shuts it in every other case.
    fn round_doors(&mut self, w: &mut dyn World, cells: &[WorldCell]) {
        let mut want: HashSet<Pos> = HashSet::new();
        let mut held = HashMap::new();
        for cell in cells {
            let Some(door) = cell.door else { continue };
            if self.colonists.iter().any(|c| self.needs_door(w, c, cell, door)) && self.hold_prisoner(w, cell, &mut held) {
                want.insert(door);
            }
        }
        // The prisoners are pinned before any door moves.
        self.rt.jail.held = held;
        for &door in &want {
            if self.rt.jail.opened.insert(door) || w.property(door, "open").as_deref() == Some("false") {
                w.set_door(door, true);
                w.set_door([door[0], door[1] + 1, door[2]], true);
            }
        }
        let doors: HashSet<Pos> = cells.iter().filter_map(|c| c.door).chain(self.rt.jail.opened.iter().copied()).collect();
        for door in doors {
            // An arrested colonist's door waits until they are in.
            if want.contains(&door) || self.rt.jail.admit.values().any(|d| *d == door) {
                continue;
            }
            let ours = self.rt.jail.opened.remove(&door);
            let cell = cells.iter().find(|c| c.door == Some(door));
            let of_cell = |c: &&Colonist| cell.is_some_and(|cell| c.prisoner.as_ref().is_some_and(|p| p.cot == cell.cot));
            // A released or escaping prisoner's door stays open.
            if self.colonists.iter().filter(of_cell).any(|c| c.leaving.is_some()) {
                continue;
            }
            // A door left open on a prisoner (the camp reloaded mid-round) is shut; a powered one is
            // the player's.
            let left_open = !ours
                && w.property(door, "open").as_deref() == Some("true")
                && w.property(door, "powered").as_deref() != Some("true")
                && self.colonists.iter().filter(of_cell).any(|c| cell.is_some_and(|cell| w.colonist_pos(c.id).is_some_and(|p| within(p, cell, 0.5))));
            if ours || left_open {
                w.set_door(door, false);
                w.set_door([door[0], door[1] + 1, door[2]], false);
            }
        }
    }

    /// Walking back out of a cell (see `Duty::Out`).
    #[allow(clippy::too_many_arguments)]
    fn out_round(&mut self, w: &mut dyn World, i: usize, now: u64, cot: Pos, since: u64, pos: Option<[f64; 3]>, cells: &[WorldCell]) -> (bool, Option<Duty>) {
        let id = self.colonists[i].id;
        let (Some(pos), Some(cell)) = (pos, cells.iter().find(|c| c.cot == cot)) else { return (true, None) };
        if now > since + DUTY_TIMEOUT || door_side(pos, cell).is_none_or(|t| t < OUTSIDE_T) {
            return (true, None);
        }
        if let Some(out) = outside_door(cell) {
            super::infest::civil_walk(self, i, w, out, 1.0);
        }
        (false, Some(Duty::Out { cot, since }))
    }

    /// A carrier's round: fetch the downed creature, then bring it to a cot. The captive is never
    /// dropped: a refused lock-up is retried, a taken cot is swapped for a free one, and with no free
    /// cell the carrier waits at the prison door holding it.
    fn carry(&mut self, w: &mut dyn World, i: usize, now: u64, d: (u64, Kind, Pos, bool, u64, u64), cells: &[WorldCell], pos: Option<[f64; 3]>) -> (bool, Option<Duty>) {
        let (target, kind, mut cot, picked, since, mut next_try) = d;
        let id = self.colonists[i].id;
        let keep = |cot: Pos, picked: bool, since: u64, next_try: u64| Some(Duty::Carry { target, kind, cot, picked, since, next_try });
        if !picked {
            let Some(pos) = pos else {
                self.rt.jail.spared.remove(&target);
                return (true, None);
            };
            if now > since + DUTY_TIMEOUT {
                self.rt.jail.spared.remove(&target);
                return (true, None);
            }
            let Some(t) = self.rt.threats.iter().find(|t| t.handle == target).cloned() else {
                // Gone (killed or recovered and left).
                self.rt.jail.spared.remove(&target);
                return (true, None);
            };
            let at = block_of(t.pos);
            if dist2(pos, at) < NEAR2 {
                // The record first: capture and transit are never apart.
                self.jail_save.transit.retain(|t| t.carrier != id);
                let turned_record = self
                    .raid_ai
                    .fates
                    .downed
                    .iter()
                    .find(|d| super::raid_fate::handle(d.uuid) == target)
                    .and_then(|d| d.turned_record)
                    .or_else(|| {
                        self.raids
                            .active
                            .as_ref()
                            .and_then(|r| r.points.iter().flat_map(|p| &p.members).find(|m| super::raid_fate::handle(m.uuid) == target))
                            .and_then(|m| m.turned_record)
                    });
                let faction = turned_record
                    .and_then(|rec_id| self.kidnapped.iter().find(|r| r.info.record_id == rec_id).map(|r| r.info.faction))
                    .or_else(|| Some(kind.default_faction()));
                self.jail_save.transit.push(Transit { carrier: id, kind, faction, cot, since: now, turned_record });
                if w.capture(id, target).is_ok() {
                    self.rt.jail.spared.remove(&target);
                    self.rt.jail.events.push(JailEvent::Captured { kind, faction });
                    return (false, keep(cot, true, now, 0));
                }
                self.jail_save.transit.retain(|t| t.carrier != id);
            }
            super::infest::civil_walk(self, i, w, at, 1.1);
            return (false, keep(cot, false, since, 0));
        }
        // Carried: a cot that is gone or taken meanwhile is swapped for the nearest free one.
        if !self.cot_open(cells, cot, id) {
            if let Some(c) = self.nearest_free_cot(cells, cot, Some(id)) {
                cot = c;
                self.set_transit_cot(id, cot);
            }
        }
        let Some(pos) = pos else {
            // Unloaded mid-carry: the captive is put in its cell anyway (kept and retried if refused).
            let locked = self.cot_open(cells, cot, id) && self.lock_up(w, Some(id), kind, cot, now);
            return if locked { (true, None) } else { (false, keep(cot, true, since, next_try)) };
        };
        // The captive is put in the cell from the doorway: the iron door is shut to the carrier.
        let at_door = cells.iter().find(|c| c.cot == cot).and_then(|c| c.door).is_some_and(|d| dist2(pos, d) < NEAR2);
        let ready = dist2(pos, cot) < NEAR2 || at_door || now > since + 2 * DUTY_TIMEOUT;
        if ready && now >= next_try {
            if self.cot_open(cells, cot, id) && self.lock_up(w, Some(id), kind, cot, now) {
                return (true, None);
            }
            next_try = now + RETRY_EVERY;
            if !self.cot_open(cells, cot, id) && self.rt.jail.waiting_said.is_none_or(|t| now >= t + u64::from(prison::DAY) || now < t) {
                self.rt.jail.waiting_said = Some(now);
                let name = self.colonists[i].name.clone();
                self.rt.jail.notes.push(line!("message.foundry_settlements.captive_waiting", "%s still holds a captive: no free cell.", name));
            }
        }
        if ready {
            // At the door (or the cot) with a captive no cell takes yet: wait there.
            let door = cells.iter().find(|c| c.cot == cot).and_then(|c| c.door).unwrap_or(cot);
            if dist2(pos, door) > NEAR2 {
                super::infest::civil_walk(self, i, w, door, 1.0);
            }
            return (false, keep(cot, true, since, next_try));
        }
        super::infest::civil_walk(self, i, w, cot, 1.0);
        (false, keep(cot, true, since, next_try))
    }

    /// Cots a prisoner holds, a carrier is bringing someone to, or a transit is bound for (ignoring `except`'s).
    pub(crate) fn held_cots(&self, except: Option<ColonistId>) -> Vec<Pos> {
        let mut held: Vec<Pos> = self.colonists.iter().filter_map(|c| c.prisoner.as_ref().map(|p| p.cot)).collect();
        held.extend(self.colonists.iter().filter(|c| Some(c.id) != except).filter_map(|c| match &c.duty {
            Some(Duty::Carry { cot, .. }) => Some(*cot),
            _ => None,
        }));
        held.extend(self.jail_save.transit.iter().filter(|t| Some(t.carrier) != except).map(|t| t.cot));
        held
    }

    /// Whether `cot` is a cell's and nobody but `carrier` holds it.
    fn cot_open(&self, cells: &[WorldCell], cot: Pos, carrier: ColonistId) -> bool {
        cells.iter().any(|c| c.cot == cot) && !self.held_cots(Some(carrier)).contains(&cot)
    }

    /// The free cot closest to `near` (ignoring `carrier`'s own claim).
    fn nearest_free_cot(&self, cells: &[WorldCell], near: Pos, carrier: Option<ColonistId>) -> Option<Pos> {
        let held = self.held_cots(carrier);
        cells.iter().map(|c| c.cot).filter(|c| !held.contains(c)).min_by_key(|c| (0..3).map(|k| i64::from(c[k] - near[k]).pow(2)).sum::<i64>())
    }

    fn set_transit_cot(&mut self, carrier: ColonistId, cot: Pos) {
        if let Some(t) = self.jail_save.transit.iter_mut().find(|t| t.carrier == carrier) {
            t.cot = cot;
        }
    }

    /// The carried captive is put in the cell: a prisoner colonist stands there in the uniform, and
    /// its transit record (if any) is done.
    fn lock_up(&mut self, w: &mut dyn World, carrier: Option<ColonistId>, kind: Kind, cot: Pos, now: u64) -> bool {
        let turned_rec = carrier
            .and_then(|c| self.jail_save.transit.iter().find(|t| t.carrier == c))
            .and_then(|t| t.turned_record);
        if let Some(rec_id) = turned_rec {
            if let Some(name) = self.kidnapped.iter().find(|r| r.info.record_id == rec_id).map(|r| r.info.name.clone()) {
                return match w.jail(&name, cot) {
                    Ok(uuid) => {
                        if let Some(cid) = super::turned::on_captured(self, rec_id, cot, now) {
                            if let Some(idx) = self.index(cid) {
                                self.colonists[idx].uuid = uuid;
                            }
                        }
                        if let Some(c) = carrier {
                            self.jail_save.transit.retain(|t| t.carrier != c);
                        }
                        self.rt.jail.notes.push(line!("message.foundry_settlements.prisoner_locked", "%s was locked in a cell.", name));
                        true
                    }
                    Err(_) => false,
                };
            }
        }
        let name = format!("{} {}", kind.title(), self.next_id);
        match w.jail(&name, cot) {
            Ok(uuid) => {
                let faction = carrier.and_then(|c| self.jail_save.transit.iter().find(|t| t.carrier == c)).and_then(|t| t.faction);
                self.add_prisoner_of(uuid, &name, kind, faction, cot, now);
                if let Some(c) = carrier {
                    self.jail_save.transit.retain(|t| t.carrier != c);
                }
                self.rt.jail.notes.push(line!("message.foundry_settlements.prisoner_locked", "%s was locked in a cell.", name));
                true
            }
            Err(_) => false,
        }
    }

    /// Debug (`/foundry debug captive [name]`): a captive pillager is put straight into a free cell, as a carrier
    /// would, so the prison can be tested on Peaceful (no raiders to down). Err: no free cell, a taken name, or the
    /// world refused the spawn.
    pub fn debug_captive(&mut self, w: &mut dyn World, name: Option<&str>, now: u64) -> Result<ColonistId, Line> {
        let cells = self.jail_cells();
        let Some(cot) = self.free_cot(&cells) else {
            return Err(line!("error.foundry_settlements.no_free_cell", "no free cell: finish a prison (a warden's hut) with a free cot first"));
        };
        let name = name.map_or_else(|| format!("{} {}", Kind::Pillager.title(), self.next_id), str::to_owned);
        if self.by_name(&name).is_some() {
            return Err(line!("error.foundry_settlements.name_taken", "%s is already in the camp", name));
        }
        let Ok(uuid) = w.jail(&name, cot) else {
            return Err(line!("error.foundry_settlements.captive_refused", "the world would not place the captive"));
        };
        let id = self.add_prisoner_of(uuid, &name, Kind::Pillager, None, cot, now);
        self.rt.jail.notes.push(line!("message.foundry_settlements.prisoner_locked", "%s was locked in a cell.", name));
        Ok(id)
    }

    /// Transits whose carrier is gone or lost its duty (a save was loaded): a live carrier resumes
    /// the carry; a dead or long-lost one has the captive locked at the nearest free cot at once.
    /// Only a captive with no cell at all is lost.
    fn jail_transits(&mut self, w: &mut dyn World, now: u64, cells: &[WorldCell]) {
        if self.jail_save.transit.is_empty() {
            return;
        }
        for t in self.jail_save.transit.clone() {
            let carrier = self.index(t.carrier);
            let fresh = now < t.since || now <= t.since + 2 * DUTY_TIMEOUT;
            if let Some(i) = carrier {
                if matches!(self.colonists[i].duty, Some(Duty::Carry { picked: true, .. })) {
                    continue;
                }
                if fresh && !self.colonists[i].drafted {
                    self.abort(i);
                    self.colonists[i].duty = Some(Duty::Carry { target: 0, kind: t.kind, cot: t.cot, picked: true, since: t.since.min(now), next_try: 0 });
                    self.colonists[i].status = line!("status.foundry_settlements.capturing", "Taking a downed %s to the prison", t.kind.title().to_lowercase());
                    continue;
                }
            }
            // No carrier left: the captive is locked in at once.
            if now < self.rt.jail.orphan_next {
                continue;
            }
            if cells.is_empty() {
                self.jail_save.transit.retain(|x| x.carrier != t.carrier);
                self.rt.jail.events.push(JailEvent::Lost);
                self.rt.jail.notes.push(line!("message.foundry_settlements.captive_lost", "A captive was lost."));
                continue;
            }
            let Some(cot) = self.nearest_free_cot(cells, t.cot, Some(t.carrier)) else { continue };
            if !self.lock_up(w, Some(t.carrier), t.kind, cot, now) {
                self.rt.jail.orphan_next = now + RETRY_EVERY;
            }
        }
    }

    /// Prisoner `i`, who was `p`, joins the camp.
    fn recruit_prisoner(&mut self, w: &mut dyn World, i: usize, p: &Prisoner, now: u64) {
        let id = self.colonists[i].id;
        let c = &mut self.colonists[i];
        c.prisoner = None;
        c.sleeper = None;
        c.mood = 0;
        c.memory.record(now, super::people::EventKind::Joined);
        let name = c.name.clone();
        self.rt.jail.events.push(JailEvent::Recruited { id, by: None });
        self.credit_recruiter(id, now);
        if IMPRISONED_ON_RECRUIT {
            self.thought_one(id, &WAS_IMPRISONED, now);
        }
        super::captive_thoughts::clear_turned(self, id.0);
        if p.was_turned_captive {
            super::captive_thoughts::on_home_recruited(self, id, now);
        } else if !p.was_colonist {
            let seed = self.seed();
            super::kinship::on_join(self, id, seed, now);
        }
        w.undress(id);
        self.rt.jail.notes.push(line!("message.foundry_settlements.prisoner_recruited", "%s stopped resisting and joined the camp.", name));
    }

    fn talk_round(&mut self, w: &mut dyn World, i: usize, now: u64, prisoner: ColonistId, since: u64, pos: Option<[f64; 3]>) -> (bool, Option<Duty>) {
        let id = self.colonists[i].id;
        let keep = Some(Duty::Talk { prisoner, since });
        let (Some(pos), Some(pi)) = (pos, self.index(prisoner)) else { return (true, None) };
        if self.colonists[pi].prisoner.is_none() || self.colonists[pi].leaving.is_some() || now > since + DUTY_TIMEOUT {
            return (true, None);
        }
        let Some(at) = w.colonist_pos(prisoner) else { return (true, None) };
        if dist2(pos, block_of(at)) > NEAR2 {
            super::infest::civil_walk(self, i, w, block_of(at), 1.0);
            return (false, keep);
        }
        w.gesture(id, at, false);
        let recruiting = !self.pvp.holds(prisoner) && self.colonists[pi].prisoner.as_ref().is_some_and(|p| p.order == Order::Recruit);
        if recruiting
            && self.colonists[i].inspired(super::inspirations::Kind::InspiredRecruitment, now)
            && let Some(p) = self.colonists[pi].prisoner.take()
        {
            self.spend_inspiration(i);
            self.recruit_prisoner(w, pi, &p, now);
            self.colonists[i].xp.0[Work::Warden.index()] += 6;
            return (true, None);
        }
        let (social, opinion) = {
            let c = &self.colonists[i];
            // A persuasive warden is listened to; an iron one is not argued with.
            (c.skill(Work::Warden), if c.has_perk("Persuasive") { 1.25 } else { 1.0 })
        };
        let stopped = self.colonists[pi].prisoner.as_mut().is_some_and(|p| prison::talk(p, opinion, social));
        let pname = self.colonists[pi].name.clone();
        if stopped {
            self.rt.jail.notes.push(line!("message.foundry_settlements.prisoner_calm", "%s has stopped resisting.", pname));
        }
        let xp = &mut self.colonists[i].xp.0[Work::Warden.index()];
        *xp += 6;
        self.colonists[i].fading.practised(Work::Warden);
        (true, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn feed_round(&mut self, w: &mut dyn World, i: usize, now: u64, prisoner: ColonistId, item: Option<String>, since: u64, pos: Option<[f64; 3]>) -> (bool, Option<Duty>) {
        let id = self.colonists[i].id;
        let (Some(pos), Some(pi)) = (pos, self.index(prisoner)) else { return (true, None) };
        let cot = match self.colonists[pi].prisoner.as_ref() {
            Some(p) if self.colonists[pi].leaving.is_none() && now <= since + DUTY_TIMEOUT => p.cot,
            _ => return (true, None),
        };
        match item {
            None => {
                let Some(meal) = MEALS.iter().find(|m| self.stock_for(i, w, m) > 0 && self.seed_spare(w, m) > 0) else {
                    self.rt.jail.notes.push(line!("message.foundry_settlements.no_prison_food", "The prison has no food to bring."));
                    return (true, None);
                };
                let warden = &self.colonists[i];
                let holds = |s: &Pos| self.available(w, *s, meal) > 0 && !super::infest::forbids(self, warden, *s);
                let Some(store) = self.stock_places().filter(holds).min_by_key(|s| super::manhattan(*s, block_of(pos))) else { return (true, None) };
                if dist2(pos, store) > super::jobs::REACH2 {
                    super::infest::civil_walk(self, i, w, store, 1.0);
                    return (false, Some(Duty::Feed { prisoner, item: None, since }));
                }
                let taken = if self.is_terminal(store) { self.take_network(w, id, store, meal, 1) } else { w.take(id, store, Face::Up, meal, 1) };
                match taken {
                    Ok(n) if n > 0 => (false, Some(Duty::Feed { prisoner, item: Some((*meal).to_owned()), since })),
                    _ => (true, None),
                }
            }
            Some(meal) => {
                let trough = self.jail_cells().into_iter().find(|c| c.cot == cot).and_then(|c| c.trough).unwrap_or(cot);
                if dist2(pos, trough) > NEAR2 {
                    super::infest::civil_walk(self, i, w, trough, 1.0);
                    return (false, Some(Duty::Feed { prisoner, item: Some(meal), since }));
                }
                if w.consume(id, &meal).is_ok() {
                    self.colonists[i].fading.practised(Work::Warden);
                    if let Some(p) = self.colonists[pi].prisoner.as_mut() {
                        prison::feed(p);
                    }
                }
                (true, None)
            }
        }
    }

    /// Released and escaping prisoners walk out; an escapee first looks for a weapon in the stockpile.
    fn jail_leavers(&mut self, w: &mut dyn World, now: u64) {
        for i in (0..self.colonists.len()).rev() {
            let Some(mut leave) = self.colonists[i].leaving.clone() else { continue };
            let id = self.colonists[i].id;
            let Some(pos) = w.colonist_pos(id) else {
                self.colonists[i].leaving = Some(leave);
                continue;
            };
            if !leave.armed {
                leave.armed = true;
                let held = self.rt.stockpiles.iter().copied().find_map(|s| {
                    let near = dist2(pos, s) < 20.0 * 20.0;
                    near.then(|| w.container(s).and_then(|c| c.keys().find(|k| is_weapon(k)).cloned()).map(|k| (s, k))).flatten()
                });
                if let Some((store, weapon)) = held.filter(|_| super::hand_use::check_equip(&self.colonists[i].body, Slot::MainHand, Some("weapon"), super::hand_use::threshold(&self.rt.rules)).is_ok()) {
                    if dist2(pos, store) > super::jobs::REACH2 && now <= leave.since + 600 {
                        leave.armed = false;
                        w.walk_to(id, store, 1.2);
                    } else if w.take(id, store, Face::Up, &weapon, 1).is_ok() {
                        let _ = super::hand_use::equip(&self.colonists[i].body, w, id, Slot::MainHand, Some(&weapon), super::hand_use::threshold(&self.rt.rules));
                    }
                }
                self.colonists[i].leaving = Some(leave);
                continue;
            }
            if dist2(pos, leave.to) < 8.0 * 8.0 || now > leave.since + 4_000 {
                let (name, escaped) = (self.colonists[i].name.clone(), leave.escape);
                let mut was_colonist = false;
                if escaped {
                    if let Some(p) = self.colonists[i].prisoner.as_ref() {
                        was_colonist = p.was_colonist;
                        self.rt.jail.events.push(JailEvent::Escaped { id, kind: p.kind });
                    }
                }
                w.dismiss(id);
                self.remove(id);
                if was_colonist {
                    self.thought_all(&COLONIST_ESCAPED, now);
                }
                if escaped {
                    self.rt.jail.notes.push(line!("message.foundry_settlements.prisoner_gone", "%s escaped and is gone.", name));
                }
                continue;
            }
            w.walk_to(id, leave.to, 1.3);
            if leave.escape {
                self.fight_out(w, id, pos, now);
            }
            self.colonists[i].leaving = Some(leave);
        }
    }
}

impl Camp {
    /// The cell's decor mood: the room's impressiveness as a bedroom's (B-5 table, raw, shown x2)
    /// [unsourced: the Thoughts page rows for prison cells were not readable].
    fn cell_decor(&self, cot: Pos) -> i32 {
        self.rt.rooms.room_at(cot).filter(|r| matches!(r.role, super::rooms::Role::PrisonCell | super::rooms::Role::PrisonBarracks)).map_or(0, |r| super::room_mood::impressiveness_mood(r.stats.impressiveness, true) * super::thoughts::SCALE)
    }

    /// Starts the escape of `id` (a prisoner): its door opens and the cells it reaches join in.
    fn begin_escape(&mut self, w: &mut dyn World, id: ColonistId, seed: u64, now: u64, cells: &[WorldCell]) {
        let Some(p) = self.index(id).and_then(|i| self.colonists[i].prisoner.clone()) else { return };
        let others: Vec<Prisoner> = self.colonists.iter().filter_map(|c| c.prisoner.clone()).collect();
        let esc = prison::escape(seed, &p, &others);
        let mut out = vec![id];
        out.extend(esc.joiners.iter().filter_map(|j| self.colonists.iter().find(|c| c.id.0 as u64 == *j).map(|c| c.id)));
        for o in out {
            self.start_leaving(w, o, true, now, cells);
        }
        let name = self.colonists[self.index(id).unwrap_or(0)].name.clone();
        self.rt.jail.notes.push(line!("message.foundry_settlements.prison_break", "Prison break! %s is out of the cell.", name));
    }

    /// A jailbreaker (a colonist in a break, B-7) opens the cell door nearest to it and every cell
    /// the escape reaches empties. False when no prisoner is held or the breaker is not in the world.
    pub fn start_jailbreak(&mut self, w: &mut dyn World, breaker: ColonistId, now: u64) -> bool {
        let Some(at) = w.colonist_pos(breaker) else { return false };
        let cells = self.jail_cells();
        let nearest = self.prisoners().into_iter().filter(|&i| self.colonists[i].leaving.is_none() && !self.pvp.holds(self.colonists[i].id)).filter_map(|i| Some((i, dist2(at, self.colonists[i].prisoner.as_ref()?.cot)))).min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((i, _)) = nearest else { return false };
        let id = self.colonists[i].id;
        let seed = now ^ u64::from(self.owner as u32);
        self.begin_escape(w, id, seed, now, &cells);
        true
    }

    /// A prisoner is sold (B-6 wires the trade): it leaves the world, everybody minds. `None`: no such prisoner.
    pub fn sell_prisoner(&mut self, w: &mut dyn World, id: ColonistId, now: u64) -> Option<Kind> {
        let kind = self.index(id).and_then(|i| self.colonists[i].prisoner.as_ref().map(|p| p.kind))?;
        if self.pvp.holds(id) {
            return None;
        }
        w.dismiss(id);
        self.remove(id);
        self.rt.jail.events.push(JailEvent::Sold { kind });
        self.thought_all(&PRISONER_SOLD, now);
        Some(kind)
    }

    /// `/foundry arrest <name>`: asked now, done at the next prison tick.
    pub fn request_arrest(&mut self, name: &str) {
        self.rt.jail.arrests.push(name.to_owned());
    }

    fn jail_arrests(&mut self, w: &mut dyn World, now: u64) {
        for name in std::mem::take(&mut self.rt.jail.arrests) {
            let spaced = name.replace('_', " ");
            let guest = self.trade.guests.iter().find(|g| g.name.eq_ignore_ascii_case(&name) || g.name.eq_ignore_ascii_case(&spaced)).map(|g| g.uuid);
            let colonist = self.colonists.iter().find(|c| c.prisoner.is_none() && (c.name.eq_ignore_ascii_case(&name) || c.name.eq_ignore_ascii_case(&spaced))).map(|c| c.id);
            // The arrester: the free colonist with the best Social (the warden's skill), never the target.
            let arrester = self.colonists.iter().filter(|c| c.prisoner.is_none() && Some(c.id) != colonist && !c.incapable_of_violence() && !c.incapable(Work::Warden)).max_by_key(|c| c.skill(Work::Warden)).map(|c| c.id);
            let result = match (guest, colonist, arrester) {
                (_, _, None) => Arrest::Refused(line!("message.foundry_settlements.arrest_nobody", "Nobody is free to make an arrest.")),
                (Some(g), _, Some(a)) => self.arrest_guest(w, g, a, now),
                (None, Some(c), Some(a)) => self.arrest_colonist(w, c, a, now),
                (None, None, _) => Arrest::Refused(line!("message.foundry_settlements.arrest_unknown", "%s is nobody you can arrest.", name.clone())),
            };
            match result {
                Arrest::Jailed(id) => {
                    let n = self.index(id).map(|i| self.colonists[i].name.clone()).unwrap_or(name);
                    self.rt.jail.notes.push(line!("message.foundry_settlements.arrested", "%s was arrested and locked in a cell.", n));
                }
                Arrest::Failed { .. } => self.rt.jail.notes.push(line!("message.foundry_settlements.arrest_failed", "The arrest of %s failed: they fight back.", name)),
                Arrest::Refused(l) => self.rt.jail.notes.push(l),
            }
        }
    }

    fn no_cell() -> Arrest {
        Arrest::Refused(line!("message.foundry_settlements.no_cell", "No free prison cell for a captive."))
    }

    fn arrester_social(&self, arrester: ColonistId) -> u32 {
        self.index(arrester).map_or(0, |i| self.colonists[i].skill(Work::Warden))
    }

    /// Arrests a visiting guest (wanderer, refugee, visitor, caravan member). Success: it is locked
    /// in the first free cell as an innocent of its faction, everybody minds, the faction turns
    /// hostile. Failure: it fights back and counts as guilty for a day.
    pub fn arrest_guest(&mut self, w: &mut dyn World, uuid: u128, arrester: ColonistId, now: u64) -> Arrest {
        let Some(gi) = self.trade.guests.iter().position(|g| g.uuid == uuid) else { return Arrest::Refused(line!("message.foundry_settlements.arrest_unknown", "%s is nobody you can arrest.", "?")) };
        let Some(cot) = self.free_cot(&self.jail_cells()) else { return Self::no_cell() };
        let g = &self.trade.guests[gi];
        let name = g.name.clone();
        // A caravan member saved before guests had factions belongs to the caravan's.
        let faction = g.faction.or_else(|| self.trade.caravan.as_ref().filter(|_| g.caravan).map(|c| c.faction));
        if !prison::arrest_roll(now ^ uuid as u64, uuid as u64, self.arrester_social(arrester)) {
            self.rt.jail.angry_guests.insert(uuid, now + GUILTY_FOR);
            // The colony sim: a guest that is arrested and fights free turns on the arrester.
            w.guest_attack(uuid, arrester, GUEST_BLOW);
            return Arrest::Failed { berserk: false };
        }
        let Ok(new_uuid) = w.jail(&name, cot) else { return Self::no_cell() };
        w.guest_remove(uuid);
        let gone = self.trade.guests.remove(gi);
        let id = self.add_guest_prisoner(new_uuid, &gone, faction, cot, now);
        self.mark_guilty(id, uuid, now);
        self.rt.jail.events.push(JailEvent::Captured { kind: Kind::Innocent, faction });
        self.thought_all(&TRAVELER_ARRESTED, now);
        Arrest::Jailed(id)
    }

    /// Arrests one of the camp's own colonists. Success: it walks to the first free cell (the door
    /// is held open until it is in) and keeps its record (`was_colonist`). Failure: it goes berserk
    /// (a debug-style break) and counts as guilty for a day.
    pub fn arrest_colonist(&mut self, w: &mut dyn World, target: ColonistId, arrester: ColonistId, now: u64) -> Arrest {
        let Some(ti) = self.index(target) else { return Arrest::Refused(line!("message.foundry_settlements.arrest_unknown", "%s is nobody you can arrest.", "?")) };
        if self.colonists[ti].prisoner.is_some() || target == arrester {
            return Arrest::Refused(line!("message.foundry_settlements.arrest_unknown", "%s is nobody you can arrest.", self.colonists[ti].name.clone()));
        }
        // A prisoner can be sold or executed, so nobody is arrested out of a caravan party.
        if self.colonists[ti].on_caravan.is_some() || self.colonist_away_on_caravan(ti) {
            return Arrest::Refused(line!("message.foundry_settlements.colonist_on_caravan", "%s is with a caravan.", self.colonists[ti].name.clone()));
        }
        let cells = self.jail_cells();
        let Some(cot) = self.free_cot(&cells) else { return Self::no_cell() };
        let uuid = self.colonists[ti].uuid;
        if !prison::arrest_roll(now ^ uuid as u64, uuid as u64, self.arrester_social(arrester)) {
            self.rt.jail.angry_guests.insert(uuid, now + GUILTY_FOR);
            let berserk = self.colonists[ti].mind.active.is_none() && {
                let kind = super::mind::BreakKind::Berserk;
                self.start_break(ti, w, kind, kind.tier(), None, super::mind::Cause::Debug, now)
            };
            return Arrest::Failed { berserk };
        }
        if !self.imprison(ti, cot, now) {
            return Self::no_cell();
        }
        if let Some(door) = cells.iter().find(|c| c.cot == cot).and_then(|c| c.door) {
            w.set_door(door, true);
            w.set_door([door[0], door[1] + 1, door[2]], true);
            self.rt.jail.admit.insert(target, door);
        }
        w.walk_to(target, cot, 1.0);
        Arrest::Jailed(target)
    }

    /// The camp's own colonist `i` becomes the prisoner of `cot`.
    pub(crate) fn imprison(&mut self, i: usize, cot: Pos, now: u64) -> bool {
        let (id, uuid) = (self.colonists[i].id, self.colonists[i].uuid);
        self.abort(i);
        let seed = uuid as u64 ^ (uuid >> 64) as u64;
        let Some(cap) = prison::capture_of(seed, id.0 as u64, Kind::Innocent, None, true, false, Some(cot)) else { return false };
        let mut p = cap.prisoner;
        p.was_colonist = true;
        self.colonists[i].prisoner = Some(p);
        self.colonists[i].status = line!("status.foundry_settlements.prisoner", "Prisoner");
        self.mark_guilty(id, uuid, now);
        self.thought_all(&TRAVELER_ARRESTED, now);
        true
    }

    /// A target that fought an earlier arrest off within the last day is guilty now.
    fn mark_guilty(&mut self, id: ColonistId, uuid: u128, now: u64) {
        let until = self.rt.jail.angry_guests.remove(&uuid).filter(|u| *u > now);
        if let (Some(until), Some(p)) = (until, self.index(id).and_then(|i| self.colonists[i].prisoner.as_mut())) {
            p.guilty_until = until;
        }
    }
}

/// The `/foundry prisoners` row.
pub fn prisoner_line(name: &str, mood: i32, p: &super::prison::Prisoner) -> Line {
    let mood = super::line::signed(&mood.to_string());
    line!("message.foundry_settlements.prisoner_row", "%s (%s): resistance %s, mood %s, fed %s, order: %s", name, format!("{:?}", p.kind), format!("{:.1}", p.resistance), mood, format!("{:.0}%", p.food * 100.0), p.order.name())
}
