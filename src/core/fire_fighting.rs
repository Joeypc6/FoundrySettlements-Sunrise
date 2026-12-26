//! FIRE-F4: firefighting (FIRE.md section 7). Colonists with the Firefight priority beat fire records
//! down (a blow takes [`BLOW`] off the size), throw water at big ones, beat the flames off each other,
//! and leave an inferno's middle alone. The alarm rings the colony's bells and says where it burns.
//!
//! Fire work is not on the job board: a fire can't wait for a free hand. [`Camp::send_firefighters`]
//! hands it out at each dispatch pass, claimed by [`JobKey::Extinguish`] or [`JobKey::BeatOut`].
//!
//! No world scans: the fire records are the targets, bells and water are the ones the camp already
//! knows.

use super::camp::{Camp, STARVING, Task, TaskKind, block_of, standable};
use super::fire::{BeatTarget, Fire, Safety, safety_factor};
use super::fire_materials::{FACES, offset};
use super::jobs::{Action, JobKey, Stage};
use super::people::Trait;
use super::{ColonistId, Line, Pos, Reason, Work, World, manhattan, short};
use crate::line;

/// Size one blow takes off a fire or off a burning colonist: 32 x 0.01. [game]
pub const BLOW: f32 = 0.32;
/// Ticks between two blows; a Firefighter hut's workers are quicker. [chosen]
pub const BEAT_TICKS: u32 = 20;
pub const HUT_BEAT_TICKS: u32 = 14;
/// Water is thrown on fires from this size. [chosen, as FIRE.md]
pub const BUCKET_FROM: f32 = 1.0;
/// Ticks of a throw, what it takes off its target and off the fires next to it. [chosen]
pub const SPLASH_TICKS: u32 = 40;
pub const SPLASH: f32 = 1.0;
pub const SPLASH_BESIDE: f32 = 0.5;
/// Ticks to fill a bucket.
const FILL_TICKS: u32 = 10;
/// How far from a fire water may be to be worth a bucket.
pub const WATER_RANGE: f64 = 24.0;
/// A fighter stands this far sideways at most, and this far under the fire (with a bucket, higher).
pub const REACH_SIDE: i32 = 3;
pub const REACH_UP: i32 = 4;
pub const BUCKET_UP: i32 = 5;
/// Sleepers this near a fire are woken for it.
pub const WAKE_RANGE: u32 = 48;
/// A cluster (fires within [`CLUSTER_GAP`] of each other) this big in total is an inferno. [chosen]
pub const INFERNO_SIZE: f32 = 15.0;
pub const CLUSTER_GAP: i32 = 2;
/// Body points of burns in one incident after which a fighter stops. [chosen]
pub const BURNS_QUIT: f32 = 20.0;
/// The bells' and the chat's pauses.
pub const BELL_EVERY: u64 = 100;
pub const CHAT_EVERY: u64 = 600;
/// Targets and clusters are worked out at most this often.
const PLAN_FIRES: u64 = 60;
/// A fighter that could not get to a fire leaves it alone this long.
const SKIP_TICKS: u64 = 100;
/// Most fighters sent in one dispatch pass (path requests stay bounded).
const SEND_PER_PASS: usize = 4;

pub const BELL: &str = "minecraft:bell";
pub const BUCKET: &str = "minecraft:bucket";
/// DEF4: how near a fire sets a popper off: well inside the foam's reach.
const POPPER_REACH: f64 = 5.0;
pub const WATER_BUCKET: &str = "minecraft:water_bucket";

/// Something to put out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub what: BeatTarget,
    pub at: Pos,
    pub weight: f32,
    pub size: f32,
}

/// `weight x size / (1 + distance / 16)`.
pub fn score(weight: f32, size: f32, distance: f32) -> f32 {
    weight * size / (1.0 + distance / 16.0)
}

/// Fighters a fire of `size` takes.
pub fn slots(size: f32) -> u8 {
    if size >= 1.0 { 2 } else { 1 }
}

/// What the colony is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Alarm {
    /// Where it burns: the nearest building's id (`None`: just the camp) and the direction.
    Fire { building: Option<String>, direction: Line },
    Inferno,
}

/// The camp's firefighting state: not saved.
#[derive(Clone, Debug, Default)]
pub struct FightRt {
    /// Bells the camp scan saw.
    pub bells: Vec<Pos>,
    /// An incident (or a burning colonist) was there last tick.
    pub active: bool,
    pub targets: Vec<Target>,
    /// Records that are part of an inferno, and when targets were last worked out.
    pub inferno: Vec<Pos>,
    pub planned: Option<u64>,
    /// A bell was rung by hand: priorities 3 and 4 are called too.
    pub called: bool,
    /// Fighters that caught fire or took too many burns in this incident.
    pub quit: Vec<ColonistId>,
    /// Targets a fighter could not get to: who, where, until when.
    pub skip: Vec<(ColonistId, Pos, u64)>,
    pub rang: Option<u64>,
    pub told: Option<u64>,
    pub told_inferno: Option<u64>,
    /// For the adapter to drain: bells to sound, water thrown, chat.
    pub ring: Vec<Pos>,
    pub splashes: Vec<Pos>,
    pub notes: Vec<Alarm>,
}

/// Whether `key` is fire work.
pub fn is_fire_work(key: &JobKey) -> bool {
    matches!(key, JobKey::Extinguish { .. } | JobKey::BeatOut { .. })
}

pub(crate) fn chebyshev(a: Pos, b: Pos) -> i32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs()).max((a[2] - b[2]).abs())
}

/// Whether `p` is within `grow` blocks of the box.
fn in_box(p: Pos, min: Pos, max: Pos, grow: i32) -> bool {
    (0..3).all(|k| p[k] >= min[k] - grow && p[k] <= max[k] + grow)
}

/// Each inferno's records, and which of them are its edge (at most two burning faces).
pub fn infernos(fires: &[(Pos, f32)]) -> Vec<Vec<(Pos, bool)>> {
    let mut cluster: Vec<Option<usize>> = vec![None; fires.len()];
    let mut out = Vec::new();
    for start in 0..fires.len() {
        if cluster[start].is_some() {
            continue;
        }
        cluster[start] = Some(start);
        let mut members = vec![start];
        let mut next = 0;
        while next < members.len() {
            let at = fires[members[next]].0;
            for (j, (p, _)) in fires.iter().enumerate() {
                if cluster[j].is_none() && chebyshev(at, *p) <= CLUSTER_GAP {
                    cluster[j] = Some(start);
                    members.push(j);
                }
            }
            next += 1;
        }
        if members.iter().map(|&i| fires[i].1).sum::<f32>() < INFERNO_SIZE {
            continue;
        }
        let edge = |at: Pos| FACES.iter().filter(|&&d| fires.iter().any(|(p, _)| *p == offset(at, d))).count() <= 2;
        out.push(members.iter().map(|&i| (fires[i].0, edge(fires[i].0))).collect());
    }
    out
}

/// Plants, leaves and loose logs: fought only near home.
pub(crate) fn natural(w: &dyn World, p: Pos, block: &str) -> bool {
    let path = short(block);
    path.ends_with("_log")
        || path.ends_with("_leaves")
        || path.ends_with("_sapling")
        || matches!(path, "vine" | "short_grass" | "tall_grass" | "fern" | "large_fern" | "wheat" | "carrots" | "potatoes" | "beetroots")
        || matches!(path, "cave_vines" | "cave_vines_plant" | "big_dripleaf" | "big_dripleaf_stem" | "small_dripleaf" | "azalea" | "flowering_azalea" | "moss_carpet" | "pale_moss_carpet" | "pale_hanging_moss" | "hanging_roots" | "glow_lichen" | "dead_bush")
        || ["minecraft:logs_that_burn", "minecraft:leaves", "minecraft:flowers"].iter().any(|t| w.block_in_tag(p, t))
}

/// The direction of `to` as seen from `from` (north is -z).
pub fn direction(from: Pos, to: Pos) -> Line {
    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
    let (ax, az) = (dx.abs(), dz.abs());
    if ax.max(az) <= 3 {
        return line!("direction.foundry_settlements.centre", "in the middle");
    }
    let east = dx > 0;
    let south = dz > 0;
    if ax > 2 * az {
        if east { line!("direction.foundry_settlements.east", "east") } else { line!("direction.foundry_settlements.west", "west") }
    } else if az > 2 * ax {
        if south { line!("direction.foundry_settlements.south", "south") } else { line!("direction.foundry_settlements.north", "north") }
    } else {
        match (south, east) {
            (false, true) => line!("direction.foundry_settlements.north_east", "north-east"),
            (false, false) => line!("direction.foundry_settlements.north_west", "north-west"),
            (true, true) => line!("direction.foundry_settlements.south_east", "south-east"),
            (true, false) => line!("direction.foundry_settlements.south_west", "south-west"),
        }
    }
}

impl Camp {
    /// Whether fire burns at `p`, in the cell above it, or under its feet.
    pub(crate) fn burning_cell(&self, p: Pos) -> bool {
        let cells = [p, [p[0], p[1] + 1, p[2]]];
        self.fires.fires.iter().any(|f| f.at == [p[0], p[1] - 1, p[2]] || cells.contains(&f.at) || f.visual.is_some_and(|v| cells.contains(&v)))
    }

    /// Whether a fire burns in the room at `p`, or within two blocks of it.
    pub(crate) fn burning_near(&self, p: Pos) -> bool {
        if self.fires.fires.is_empty() {
            return false;
        }
        let room = self.rt.rooms.room_at(p);
        self.fires.fires.iter().any(|f| chebyshev(f.at, p) <= 2 || room.is_some_and(|r| FACES.iter().any(|&d| r.contains(offset(f.at, d)))))
    }

    /// 1 to 4; `None` when the column is off.
    fn fight_priority(&self, i: usize) -> Option<u8> {
        let c = &self.colonists[i];
        if c.hired == Some(Work::Firefight) { Some(1) } else { c.priorities.get(Work::Firefight) }
    }

    /// Who may fight fire at all: the column on, on their feet, free, not a pyromaniac, not burning,
    /// not pulled back (every colonist is an adult).
    pub(crate) fn can_fight(&self, i: usize) -> bool {
        let c = &self.colonists[i];
        self.fight_priority(i).is_some()
            && !c.has(Trait::Pyromaniac)
            && !c.sick
            && c.burning.is_none()
            && c.mind.active.is_none()
            && !c.recreation.refuses()
            && !self.off_board(i)
            && !self.rt.downed.contains(&c.id)
            && !self.rt.fight.quit.contains(&c.id)
    }

    /// Priorities 1 and 2 drop their task at once; 3 and 4 do once a bell is rung by hand.
    fn fight_urgent(&self, i: usize) -> bool {
        self.fight_priority(i).is_some_and(|p| p <= 2 || self.rt.fight.called)
    }

    /// A fighter of this urgency stays up while there is something to put out.
    pub(crate) fn fight_holds(&self, i: usize) -> bool {
        !self.rt.fight.targets.is_empty() && self.can_fight(i) && self.fight_urgent(i)
    }

    /// Fighters on `what` now.
    fn fighters_on(&self, what: BeatTarget) -> u8 {
        let on = |k: &&JobKey| match (k, what) {
            (JobKey::Extinguish { pos, .. }, BeatTarget::Fire(at)) => *pos == at,
            (JobKey::BeatOut { who, .. }, BeatTarget::Colonist(id)) => *who == id.0,
            _ => false,
        };
        self.rt.claims.keys().filter(on).count() as u8
    }

    fn still_burns(&self, what: BeatTarget) -> bool {
        match what {
            BeatTarget::Fire(at) => self.fires.at(at).is_some(),
            BeatTarget::Colonist(id) => self.index(id).is_some_and(|i| self.colonists[i].burning.is_some()),
        }
    }

    /// Whether the fire this colonist was sent to is out before it got to it.
    pub(crate) fn fight_stale(&self, i: usize) -> bool {
        let Some(task) = &self.colonists[i].task else { return false };
        match &task.kind {
            TaskKind::Job(JobKey::Extinguish { pos, .. }) => {
                self.fires.at(*pos).is_none() && task.stages.iter().any(|s| matches!(s.action, Action::Beat { .. } | Action::Splash { .. }))
            }
            TaskKind::Job(JobKey::BeatOut { who, .. }) => !self.still_burns(BeatTarget::Colonist(ColonistId(*who))),
            _ => false,
        }
    }

    /// A colonist of priority 3 or 4 that finished a stage leaves its work for the fire.
    pub(crate) fn fight_after_stage(&self, i: usize) -> bool {
        let Some(task) = &self.colonists[i].task else { return false };
        let may_leave = match &task.kind {
            TaskKind::Job(key) => !is_fire_work(key) && !matches!(key, JobKey::Defend { .. } | JobKey::Rescue { .. } | JobKey::Operate { .. } | JobKey::FeedPatient { .. }),
            TaskKind::Order | TaskKind::Flee | TaskKind::Eat | TaskKind::Sleep => false,
            _ => true,
        };
        may_leave && self.can_fight(i) && self.rt.fight.targets.iter().any(|t| self.still_burns(t.what) && self.fighters_on(t.what) < slots(t.size))
    }

    /// Each tick: who must pull back, who is woken, what to fight, and the alarm.
    pub(crate) fn fight_tick(&mut self, w: &mut dyn World, now: u64) {
        let alight = self.colonists.iter().any(|c| c.burning.is_some());
        if self.fires.incidents.is_empty() && !alight {
            if std::mem::take(&mut self.rt.fight.active) {
                let f = &mut self.rt.fight;
                f.targets.clear();
                f.inferno.clear();
                f.quit.clear();
                f.skip.clear();
                (f.planned, f.called) = (None, false);
            }
            return;
        }
        let started = !std::mem::replace(&mut self.rt.fight.active, true);
        self.rt.fight.skip.retain(|s| s.2 > now);
        self.pull_back();
        self.wake_from_fire(w);
        if started || self.rt.fight.planned.is_none_or(|t| now >= t + PLAN_FIRES || now < t) {
            self.rt.fight.planned = Some(now);
            self.fire_targets(w);
        }
        if !self.fires.incidents.is_empty() && (self.fires.fires.is_empty() || self.home_fire().is_some()) {
            self.alarm(w, now);
        }
        if started {
            self.rt.dispatch_now = true;
        }
    }

    /// A fighter who catches fire or takes [`BURNS_QUIT`] points of burns stops for this incident.
    fn pull_back(&mut self) {
        for i in 0..self.colonists.len() {
            let c = &self.colonists[i];
            if self.rt.fight.quit.contains(&c.id) {
                continue;
            }
            let working = matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(k)) if is_fire_work(k));
            let burnt = self.fires.burns.get(&c.id.0).is_some_and(|&p| p >= BURNS_QUIT);
            if (working && c.burning.is_some()) || burnt {
                self.rt.fight.quit.push(c.id);
                if working {
                    self.abort(i);
                    self.colonists[i].status = line!("status.foundry_settlements.fire_pulled_back", "Pulled back from the fire");
                }
            }
        }
    }

    /// Sleepers and patients in a burning room wake up and get out; the downed among them are then
    /// carried out by the rescue job.
    fn wake_from_fire(&mut self, w: &mut dyn World) {
        if self.fires.fires.is_empty() {
            return;
        }
        for i in 0..self.colonists.len() {
            let c = &self.colonists[i];
            let resting = c.asleep || matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Sleep));
            if !resting || c.prisoner.is_some() {
                continue;
            }
            let Some(pos) = w.colonist_pos(c.id) else { continue };
            // Still on the way to a bed elsewhere: only the bed it makes for matters.
            let at = match c.task.as_ref().and_then(|t| t.stages.front()).map(|s| &s.action) {
                Some(Action::Sleep { bed }) if !c.asleep => *bed,
                _ => block_of(pos),
            };
            if !self.burning_near(at) {
                continue;
            }
            let id = c.id;
            if std::mem::take(&mut self.colonists[i].asleep) {
                let _ = w.sleep(id, None);
            }
            self.abort(i);
            self.colonists[i].sickbed = None;
            self.colonists[i].status = line!("status.foundry_settlements.fire_woken", "Woken by the fire");
            self.rt.replan = true;
        }
    }

    fn home_fire(&self) -> Option<Pos> {
        let home = self.home_area();
        self.fires.fires.iter().map(|f| f.at).find(|&p| home.contains(p))
    }

    /// How much the fire `f` in the home area matters.
    fn fire_weight(&self, w: &dyn World, f: &Fire, resting: &[Pos]) -> f32 {
        let rooms = &self.rt.rooms;
        let touches = |p: Pos| rooms.room_at(p).is_some_and(|r| FACES.iter().any(|&d| r.contains(offset(f.at, d))));
        if resting.iter().any(|&p| touches(p)) {
            return 6.0;
        }
        let home = self.orders.iter().any(|o| {
            let (min, max) = o.bounds();
            o.blueprint.building_id().is_some() && in_box(f.at, min, max, 0)
        });
        if home || self.rt.stockpiles.contains(&f.at) {
            return 4.0;
        }
        if natural(w, f.at, &f.block) { 1.0 } else { 2.0 }
    }

    /// DEF4: every loaded popper with a fire in reach bursts and smothers it.
    pub(crate) fn pop_foam(&mut self, w: &mut dyn World, now: u64, out: &mut Vec<super::defences::Effect>) {
        use super::defences::{Charge, Effect, centre, distance};
        use super::traps::TrapKind;
        if self.fires.fires.is_empty() {
            return;
        }
        let armed = self.defences.traps.iter().filter(|t| t.armed && matches!(t.kind, TrapKind::QuenchPopper | TrapKind::FoamMine));
        for pos in armed.map(|t| t.pos).collect::<Vec<_>>() {
            // An earlier one may have put the same fire out.
            if !w.chunk_ticking(pos) || !self.fires.fires.iter().any(|f| distance(centre(pos), centre(f.at)) <= POPPER_REACH) {
                continue;
            }
            self.spring(pos, now, out);
            self.spread_foam(w, pos, now);
            out.push(Effect::Boom { at: centre(pos), charge: Charge::Foam, radius: f64::from(super::fire::FOAM_RADIUS) });
        }
    }

    /// Works out the targets: burning colonists, and the fires of the home area (of an inferno only its edge).
    pub(crate) fn fire_targets(&mut self, w: &dyn World) {
        let home = self.home_area();
        let sizes: Vec<(Pos, f32)> = self.fires.fires.iter().map(|f| (f.at, f.size)).collect();
        // One that only reaches into the home area is as big as it is.
        let inferno: Vec<(Pos, bool)> = infernos(&sizes).into_iter().filter(|fires| fires.iter().any(|&(p, _)| home.contains(p))).flatten().collect();
        let resting: Vec<Pos> = self
            .colonists
            .iter()
            .filter(|c| c.asleep || self.rt.downed.contains(&c.id))
            .filter_map(|c| w.colonist_pos(c.id).map(block_of))
            .collect();
        let mut targets: Vec<Target> = Vec::new();
        for c in &self.colonists {
            if let (Some(fire), Some(pos)) = (&c.burning, w.colonist_pos(c.id)) {
                targets.push(Target { what: BeatTarget::Colonist(c.id), at: block_of(pos), weight: 10.0, size: fire.size });
            }
        }
        for f in &self.fires.fires {
            if !home.contains(f.at) || inferno.iter().any(|&(p, edge)| p == f.at && !edge) {
                continue;
            }
            targets.push(Target { what: BeatTarget::Fire(f.at), at: f.at, weight: self.fire_weight(w, f, &resting), size: f.size });
        }
        self.rt.fight.targets = targets;
        self.rt.fight.inferno = inferno.into_iter().map(|(p, _)| p).collect();
    }

    /// Every bell the camp knows: seen by its scan, a Firefighter hut's station, or part of the town
    /// hall's or a Firefighter hut's blueprint.
    fn bells(&self, w: &dyn World) -> Vec<Pos> {
        let mut bells = self.rt.fight.bells.clone();
        bells.extend(self.workplaces.iter().filter(|p| p.work == Work::Firefight).map(|p| p.station));
        for o in &self.orders {
            let Some(id) = o.blueprint.building_id() else { continue };
            if id != "townhall" && super::building::work_of(&id) != Some(Work::Firefight) {
                continue;
            }
            bells.extend(o.blueprint.parts.iter().enumerate().filter(|(_, p)| p.block == BELL).map(|(k, _)| o.part_pos(k)));
        }
        bells.sort_unstable();
        bells.dedup();
        bells.retain(|&p| w.block_id(p).as_deref() == Some(BELL));
        bells
    }

    /// The building nearest `at`, if one stands within 16 blocks of it.
    fn building_near(&self, at: Pos) -> Option<String> {
        self.orders
            .iter()
            .filter_map(|o| {
                let id = o.blueprint.building_id()?;
                let (min, max) = o.bounds();
                let away: i32 = (0..3).map(|k| (min[k] - at[k]).max(at[k] - max[k]).max(0)).sum();
                (away <= 16).then_some((away, o.id, id))
            })
            .min()
            .map(|(_, _, id)| id)
    }

    fn alarm(&mut self, w: &dyn World, now: u64) {
        let due = |last: Option<u64>, every: u64| last.is_none_or(|t| now >= t + every || now < t);
        if due(self.rt.fight.rang, BELL_EVERY) {
            self.rt.fight.rang = Some(now);
            self.rt.fight.ring = self.bells(w);
        }
        if due(self.rt.fight.told, CHAT_EVERY) {
            // The worst of them: where the help is wanted.
            let worst = self.rt.fight.targets.iter().filter(|t| matches!(t.what, BeatTarget::Fire(_))).max_by(|a, b| (a.weight * a.size).total_cmp(&(b.weight * b.size))).map(|t| t.at);
            if let Some(at) = worst.or_else(|| self.home_fire()) {
                self.rt.fight.told = Some(now);
                let heart = self.hall.unwrap_or(self.center);
                let note = Alarm::Fire { building: self.building_near(at), direction: direction(heart, at) };
                self.rt.fight.notes.push(note);
            }
        }
        if !self.rt.fight.inferno.is_empty() && due(self.rt.fight.told_inferno, CHAT_EVERY) {
            self.rt.fight.told_inferno = Some(now);
            self.rt.fight.notes.push(Alarm::Inferno);
        }
    }

    /// A player rang a bell during an incident: everybody with the column on is called.
    pub fn bell_rung(&mut self) {
        if !self.fires.incidents.is_empty() {
            self.rt.fight.called = true;
            self.rt.dispatch_now = true;
        }
    }

    /// Whether colonist `i` can be taken off what it is doing now.
    fn may_be_called(&self, i: usize, here: Pos) -> bool {
        let c = &self.colonists[i];
        let urgent = self.fight_urgent(i);
        let kind = c.task.as_ref().map(|t| &t.kind);
        if c.asleep || matches!(kind, Some(TaskKind::Sleep)) {
            return urgent && self.rt.fight.targets.iter().any(|t| manhattan(t.at, here) <= WAKE_RANGE);
        }
        match kind {
            None => true,
            Some(TaskKind::Order | TaskKind::Flee) => false,
            Some(TaskKind::Eat) => urgent && c.hunger >= STARVING,
            Some(TaskKind::Job(JobKey::Defend { .. } | JobKey::Rescue { .. } | JobKey::Operate { .. } | JobKey::FeedPatient { .. })) => false,
            Some(TaskKind::Job(key)) if is_fire_work(key) => false,
            Some(_) => urgent,
        }
    }

    /// Sends free (or called) fighters to the targets, the best scoring first.
    pub(crate) fn send_firefighters(&mut self, w: &mut dyn World, now: u64) {
        if !self.rt.fight.active || self.rt.fight.targets.is_empty() {
            return;
        }
        let mut fighters: Vec<((u8, bool, u32), usize)> = (0..self.colonists.len())
            .filter(|&i| self.can_fight(i))
            .filter_map(|i| {
                let here = block_of(w.colonist_pos(self.colonists[i].id)?);
                if !self.may_be_called(i, here) {
                    return None;
                }
                let near = self.rt.fight.targets.iter().map(|t| manhattan(t.at, here)).min()?;
                Some(((self.fight_priority(i)?, self.colonists[i].asleep, near), i))
            })
            .collect();
        fighters.sort_unstable();
        let mut sent = 0;
        for (_, i) in fighters {
            if sent >= SEND_PER_PASS {
                break;
            }
            let id = self.colonists[i].id;
            let Some(here) = w.colonist_pos(id).map(block_of) else { continue };
            let mut open: Vec<(f32, Target)> = self
                .rt
                .fight
                .targets
                .iter()
                .filter(|t| t.what != BeatTarget::Colonist(id) && !super::infest::keeps_out(self, &self.colonists[i], t.at))
                .filter(|t| self.still_burns(t.what) && self.fighters_on(t.what) < slots(t.size))
                .filter(|t| !self.rt.fight.skip.iter().any(|s| s.0 == id && s.1 == t.at))
                .map(|t| (score(t.weight, t.size, (manhattan(t.at, here)) as f32), *t))
                .collect();
            open.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.at.cmp(&b.1.at)));
            for (_, target) in open.into_iter().take(6) {
                self.rt.acting = Some(id);
                let staged = self.stage_fight(i, &target, &*w);
                self.rt.acting = None;
                let Some((key, stages, reserved, status)) = staged else { continue };
                if super::infest::barred(self, &self.colonists[i], &stages) {
                    continue;
                }
                self.abort(i);
                if std::mem::take(&mut self.colonists[i].asleep) {
                    let _ = w.sleep(id, None);
                }
                for (p, item, n) in &reserved {
                    self.reserve(*p, item, *n);
                }
                self.rt.claims.insert(key.clone(), id);
                self.colonists[i].task = Some(Task::new(TaskKind::Job(key), stages, reserved, now));
                self.colonists[i].status = status;
                sent += 1;
                break;
            }
        }
    }

    /// The stages that take colonist `i` to `target`; `None` when it can't be got at.
    #[allow(clippy::type_complexity)]
    fn stage_fight(&mut self, i: usize, target: &Target, w: &dyn World) -> Option<(JobKey, Vec<Stage>, Vec<(Pos, String, u32)>, Line)> {
        let hut = self.colonists[i].hired == Some(Work::Firefight);
        let blow = if hut { HUT_BEAT_TICKS } else { BEAT_TICKS };
        // A stage acts on the tick after its work is done.
        let blow = blow - 1;
        let hand = (0..slots(target.size)).find(|&hand| {
            let key = match target.what {
                BeatTarget::Fire(pos) => JobKey::Extinguish { pos, hand },
                BeatTarget::Colonist(who) => JobKey::BeatOut { who: who.0, hand },
            };
            !self.rt.claims.contains_key(&key)
        })?;
        match target.what {
            BeatTarget::Colonist(who) => {
                let p = self.index(who)?;
                let at = block_of(w.colonist_pos(who)?);
                let status = line!("job.foundry_settlements.beat_out", "Beat the flames off %s", self.colonists[p].name.clone());
                let stages = vec![Stage::timed(at, Action::BeatOut { who: who.0 }, blow)];
                Some((JobKey::BeatOut { who: who.0, hand }, stages, Vec::new(), status))
            }
            BeatTarget::Fire(pos) => {
                let key = JobKey::Extinguish { pos, hand };
                let status = line!("job.foundry_settlements.extinguish", "Put out a fire at %s", super::line::coords(pos));
                let inferno = self.rt.fight.inferno.contains(&pos);
                if self.fires.at(pos)?.size >= BUCKET_FROM {
                    if let Some((stages, reserved)) = self.stage_splash(i, pos, inferno, w) {
                        return Some((key, stages, reserved, status));
                    }
                }
                let stand = self.fight_spot(w, pos, i, REACH_UP, inferno)?;
                Some((key, vec![Stage::timed(stand, Action::Beat { pos }, blow)], Vec::new(), status))
            }
        }
    }

    /// A bucket's trip: a full one in hand or in stock, or an empty one filled at water near the
    /// fire; filled again after the throw where there is water.
    #[allow(clippy::type_complexity)]
    fn stage_splash(&mut self, i: usize, pos: Pos, inferno: bool, w: &dyn World) -> Option<(Vec<Stage>, Vec<(Pos, String, u32)>)> {
        let stand = self.fight_spot(w, pos, i, BUCKET_UP, inferno)?;
        let cargo = w.cargo(self.colonists[i].id);
        let water = self.water_near(w, pos);
        let mut stages = Vec::new();
        let mut reserved = Vec::new();
        let take = |from: Pos, item: &str, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>| {
            stages.push(self.supply_take_stage(w, from, item.to_owned(), 1));
            reserved.push((from, item.to_owned(), 1));
        };
        if !cargo.contains_key(WATER_BUCKET) {
            if let Some((from, _)) = self.source(w, WATER_BUCKET, stand, &[]) {
                take(from, WATER_BUCKET, &mut stages, &mut reserved);
            } else {
                let (water, at) = water?;
                if !cargo.contains_key(BUCKET) {
                    let (from, _) = self.source(w, BUCKET, stand, &[])?;
                    take(from, BUCKET, &mut stages, &mut reserved);
                }
                stages.push(Stage::timed(at, Action::FillBucket { water }, FILL_TICKS));
            }
        }
        stages.push(Stage::timed(stand, Action::Splash { pos }, SPLASH_TICKS - 1));
        if let Some((water, at)) = water {
            stages.push(Stage::timed(at, Action::FillBucket { water }, FILL_TICKS));
        }
        Some((stages, reserved))
    }

    /// Known water within [`WATER_RANGE`] of `at`, nearest first, and where to stand to fill from it.
    pub(crate) fn water_near(&self, w: &dyn World, at: Pos) -> Option<(Pos, Pos)> {
        let near = |p: Pos| (0..3).map(|k| f64::from(p[k] - at[k]).powi(2)).sum::<f64>() <= WATER_RANGE * WATER_RANGE;
        let mut known: Vec<Pos> = self.rt.grounds.water.iter().map(|c| c.0).chain(self.rt.ponds.iter().copied()).filter(|&p| near(p) && w.is_water(p)).collect();
        known.sort_by_key(|p| (manhattan(*p, at), *p));
        known.into_iter().take(8).find_map(|water| {
            let stand = super::fishing::stand_near(w, water, at)?;
            (!self.burning_cell(stand)).then_some((water, stand))
        })
    }

    /// Where to stand to fight the fire at `at`: free of fire, within [`REACH_SIDE`] sideways and `up`
    /// under it, nobody else's spot; in an inferno never with three fires within two blocks.
    pub(crate) fn fight_spot(&self, w: &dyn World, at: Pos, i: usize, up: i32, inferno: bool) -> Option<Pos> {
        let taken: Vec<Pos> = self
            .colonists
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .filter_map(|(_, c)| c.task.as_ref())
            .flat_map(|t| t.stages.iter().filter(|s| matches!(s.action, Action::Beat { .. } | Action::Splash { .. })).map(|s| s.at))
            .collect();
        let here = w.colonist_pos(self.colonists[i].id).map(block_of).unwrap_or(self.center);
        let mut best: Option<((i32, i32, u32), Pos)> = None;
        for dy in -up..=2 {
            for dx in -REACH_SIDE..=REACH_SIDE {
                for dz in -REACH_SIDE..=REACH_SIDE {
                    let p = [at[0] + dx, at[1] + dy, at[2] + dz];
                    let rank = (dx.abs().max(dz.abs()), dy.abs(), manhattan(here, p));
                    if best.is_some_and(|(b, _)| rank >= b) || taken.contains(&p) || !standable(w, p) || self.burning_cell(p) {
                        continue;
                    }
                    if inferno && self.fires.fires.iter().filter(|f| chebyshev(f.at, p) <= 2).count() >= 3 {
                        continue;
                    }
                    best = Some((rank, p));
                }
            }
        }
        best.map(|(_, p)| p)
    }

    /// A fighter could not get to its fire: it tries another for a while.
    pub(crate) fn fight_failed(&mut self, i: usize, key: &JobKey, now: u64) {
        let at = match key {
            JobKey::Extinguish { pos, .. } => Some(*pos),
            JobKey::BeatOut { who, .. } => self.rt.fight.targets.iter().find(|t| t.what == BeatTarget::Colonist(ColonistId(*who))).map(|t| t.at),
            _ => None,
        };
        if let Some(at) = at {
            self.rt.fight.skip.push((self.colonists[i].id, at, now + SKIP_TICKS));
        }
    }

    /// Ticks of work a blow or a throw is worth per tick: research makes it quicker, injuries slower.
    pub(crate) fn fight_speed(&self, i: usize) -> f32 {
        safety_factor(self, Safety::Beating) * self.colonists[i].capacities().work_speed(super::body::work_class(Work::Firefight))
    }

    /// One blow; `Ok(true)` when what it beat is out.
    pub(crate) fn do_beat(&mut self, i: usize, w: &mut dyn World, target: BeatTarget) -> Result<bool, Reason> {
        if !self.still_burns(target) {
            return Ok(true);
        }
        let id = self.colonists[i].id;
        let at = match target {
            BeatTarget::Fire(p) => Some([f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.5, f64::from(p[2]) + 0.5]),
            BeatTarget::Colonist(who) => w.colonist_pos(who),
        };
        if let Some(at) = at {
            w.gesture(id, at, true);
        }
        Ok(self.beat(w, target, BLOW))
    }

    /// A bucket of water on the fire at `pos`, and on those next to it.
    pub(crate) fn do_splash(&mut self, i: usize, w: &mut dyn World, pos: Pos) -> Result<bool, Reason> {
        if self.fires.at(pos).is_none() {
            return Ok(true);
        }
        let id = self.colonists[i].id;
        w.replace_cargo_item(id, WATER_BUCKET, BUCKET)?;
        w.gesture(id, [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5], true);
        self.rt.fight.splashes.push(pos);
        let beside: Vec<Pos> = self.fires.fires.iter().map(|f| f.at).filter(|&p| p != pos && chebyshev(p, pos) <= 1).collect();
        self.beat(w, BeatTarget::Fire(pos), SPLASH);
        for p in beside {
            self.beat(w, BeatTarget::Fire(p), SPLASH_BESIDE);
        }
        Ok(true)
    }

    pub(crate) fn do_fill(&mut self, i: usize, w: &mut dyn World, water: Pos) -> Result<bool, Reason> {
        let id = self.colonists[i].id;
        if w.cargo(id).contains_key(WATER_BUCKET) {
            return Ok(true);
        }
        if !w.is_water(water) {
            return Err(Reason::Refused("no water there".into()));
        }
        w.replace_cargo_item(id, BUCKET, WATER_BUCKET)?;
        Ok(true)
    }

    /// A Firefighter hut's worker takes a bucket along (a full one first).
    pub(crate) fn plan_bucket(&mut self, i: usize, w: &dyn World, now: u64) -> Option<Task> {
        let c = &self.colonists[i];
        let cargo = w.cargo(c.id);
        if c.hired != Some(Work::Firefight) || cargo.contains_key(WATER_BUCKET) || cargo.contains_key(BUCKET) {
            return None;
        }
        let here = w.colonist_pos(c.id).map(block_of).unwrap_or(self.center);
        let (from, item) = [WATER_BUCKET, BUCKET].into_iter().find_map(|item| self.source(w, item, here, &[]).map(|(p, _)| (p, item)))?;
        self.reserve(from, item, 1);
        let stage = self.supply_take_stage(w, from, item.to_owned(), 1);
        super::infest::hive_free(self, i, Task::new(TaskKind::Gear, vec![stage], vec![(from, item.to_owned(), 1)], now))
    }

    // ------------------------------------------------------------------------------- the players' hands

    /// The records a player's hand reaches at the cell `cell`: shown there, or burning beside it.
    fn fires_at_cell(&self, cell: Pos) -> Vec<Pos> {
        self.fires.fires.iter().filter(|f| f.visual == Some(cell) || FACES.iter().any(|&d| offset(cell, d) == f.at)).map(|f| f.at).collect()
    }

    /// A player punched the flames at `cell`: one blow on each fire they show. Whether any was there.
    pub fn punch_fire(&mut self, w: &mut dyn World, cell: Pos) -> bool {
        let reached = self.fires_at_cell(cell);
        for &at in &reached {
            self.beat(w, BeatTarget::Fire(at), BLOW);
        }
        !reached.is_empty()
    }

    /// A player poured water at `cell`: if it is there now, the fires beside it are out at once (even
    /// if it is scooped up again before their next pass).
    pub fn water_fire(&mut self, w: &mut dyn World, cell: Pos) -> bool {
        if !w.is_water(cell) {
            return false;
        }
        let mut events = Vec::new();
        for at in self.fires_at_cell(cell) {
            self.fires.douse(at, super::fire::Doused::Water, &mut events);
        }
        let any = !events.is_empty();
        self.fire_events(w, events);
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_directions_and_the_middle() {
        let say = |x, z| direction([0, 64, 0], [x, 64, z]).to_english();
        assert_eq!(say(0, -20), "north");
        assert_eq!(say(20, 0), "east");
        assert_eq!(say(-20, 20), "south-west");
        assert_eq!(say(2, -3), "in the middle");
    }
}
