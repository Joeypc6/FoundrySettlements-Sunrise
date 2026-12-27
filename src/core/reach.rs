//! #670, #674: one reach check, a cached and budgeted walk to a stand spot, decides both which monsters get fought and which jobs, chests and meals are taken.

use std::collections::{HashMap, HashSet, VecDeque};

use super::camp::{block_of, Camp, THREAT_EVERY};
use super::jobs::{Detail, Job, JobKey};
use super::pathing::{Cell, Probe, Traversal};
use super::{manhattan, ColonistId, Creature, Pos, Vec3, Work, World};

/// Ticks without gaining ground before a melee chase ends.
pub const GIVE_UP_TICKS: u64 = 60;
/// How long a given-up monster stays ignored while it stays where it was; half of it even after it has moved, unless
/// it comes within a few blocks.
const IGNORE_TICKS: u64 = 1200;
/// Probe cells plus A* node allowances across all workers and monsters per tick.
/// Without a remaining allowance, ordinary checks leave the verdict to walking.
pub const BUDGET: usize = 24_000;
/// What one A* search is charged: its visited-cell limit.
const SEARCH_COST: usize = super::pathing::MAX_VISITED;
/// Largest walkable area scanned around a target before the check gives up and lets the walk decide.
const REGION_CAP: usize = 1_500;
/// Largest closed area around a colonist that is scanned to tell it is shut in, away from a monster on open ground.
const SHUT_IN_CAP: usize = 128;
/// Answers kept at most; past it the cache starts over.
const CACHE_MAX: usize = 2_048;
/// A block change this near a target (in each axis) makes its verdicts stale.
const FORGET: i32 = 12;
/// A site's unreachable verdict is redone after this long even with no block change nearby (a far door, a moved colonist).
const RECHECK: u64 = 6_000;
/// A site found reachable (or undecided) is not looked at again for this long.
const FRESH: u64 = 400;
/// A monster's answer is dropped after this long, or when it or the colonist moved.
const MONSTER_TICKS: u64 = 100;
/// Jobs one colonist may skip in a single pass.
const TRIES: usize = 8;
/// Would-be fighters asked about a threat before it gets no fight job.
const ASKED: usize = 4;
/// Stores looked at per colonist and pass.
const STORES: usize = 4;
/// A monster that hurt someone this recently counts, reachable or not.
const HIT_TICKS: u64 = 200;
const HIT_NEAR: f64 = 24.0;
const SHOOT_RANGE: f64 = 30.0;
/// Squared blocks a monster or colonist may move before an old answer is dropped.
const MOVED2: f64 = 9.0;

/// Where a colonist may stand while it works on or fights a target: around it horizontally, `below` under it and `above` over it, within `reach_sq` of the eyes.
#[derive(Clone, Copy, Debug)]
pub struct Spots {
    around: i32,
    below: i32,
    above: i32,
    reach_sq: f64,
}

/// Placing, digging, hauling: a block's reach.
pub const WORK: Spots = Spots { around: 4, below: 4, above: 1, reach_sq: 4.5 * 4.5 };
/// Cable under a road: worked through the surface from two or three blocks over it (#233).
pub const BURIED: Spots = Spots { above: 3, ..WORK };
/// Building: up to [`super::camp::BUILD_UP`] above the feet, as a builder places and digs from where it stands.
const BUILD: Spots = Spots { around: 4, below: super::camp::BUILD_UP as i32, above: 1, reach_sq: 13.0 * 13.0 };
/// A blow: next to the monster.
pub const MELEE: Spots = Spots { around: 2, below: 2, above: 1, reach_sq: 2.5 * 2.5 };

/// What a colonist does about a monster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Walk to it or shoot it.
    Fight,
    /// It cannot be fought but it hits someone: take cover.
    Cover,
    /// Out of reach and harmless: no alarm, no fight.
    Ignore,
}

/// What was asked about: a cell to work on, or a monster that moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Subject {
    Site(Pos),
    Build(Pos),
    Monster(u64),
}

impl Subject {
    fn spots(self) -> Spots {
        match self {
            Subject::Site(_) => WORK,
            Subject::Build(_) => BUILD,
            Subject::Monster(_) => MELEE,
        }
    }

    fn ttl(self, reachable: bool) -> u64 {
        match self {
            Subject::Site(_) | Subject::Build(_) if reachable => FRESH,
            Subject::Site(_) | Subject::Build(_) => RECHECK,
            Subject::Monster(_) => MONSTER_TICKS,
        }
    }
}

#[derive(Clone, Debug)]
struct Seen {
    from: Vec3,
    to: Vec3,
    at: u64,
    /// Why nobody could walk there; `None` when a way exists or the check could not tell.
    why: Option<&'static str>,
}

type PickupKey = (ColonistId, u64, Pos, Traversal);

/// Runtime only.
#[derive(Clone, Debug, Default)]
pub struct ReachRt {
    pub now: u64,
    spent: usize,
    pickups: HashMap<PickupKey, (Vec3, Vec3, Pos)>,
    /// Only attempted searches may delay a repeat. An incomplete search waits
    /// one planning interval. A deferred probe has no verdict or cooldown.
    pickup_misses: HashMap<PickupKey, (Vec3, Vec3, u64)>,
    missed_pickup_this_tick: bool,
    /// A deferred worker gets the first new pickup probe on a later tick.
    pickup_waiters: VecDeque<ColonistId>,
    pickup_turn: Option<ColonistId>,
    /// Which still-unclaimed ground stack to try when this job resumes.
    ground_resume: HashMap<(ColonistId, JobKey), (u64, u64)>,
    pub(super) deferred: HashSet<(ColonistId, JobKey)>,
    /// What each colonist could cross when last asked, so `blocks` reads the matching answer.
    ability: HashMap<ColonistId, Traversal>,
    seen: HashMap<(ColonistId, Subject, Traversal), Seen>,
    told: HashSet<Pos>,
    gave_up: HashMap<(ColonistId, u64), (Vec3, u64)>,
    hits: Vec<(ColonistId, String, u64)>,
    /// Threats that none of the nearest would-be fighters reaches or shoots: no fight job for them.
    pub blocked: HashSet<u64>,
    /// Those of them that also hurt nobody: no alarm either.
    pub harmless: HashSet<u64>,
    /// Threats a full check found a way to, and those it found none to (#668).
    open: HashSet<u64>,
    walled: HashSet<u64>,
    /// The last monster check ran out of the tick's budget.
    unjudged: bool,
    /// Who could not fight which monster when last asked, and until when that holds.
    no_way: HashMap<(ColonistId, u64), u64>,
}

fn apart2(a: Vec3, b: Vec3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum()
}

fn centre(p: Pos) -> Vec3 {
    [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]
}

impl ReachRt {
    #[cfg(test)]
    pub(super) fn charged(&self) -> usize { self.spent }

    #[cfg(test)]
    pub(super) fn pickup_waiters(&self) -> &VecDeque<ColonistId> { &self.pickup_waiters }

    pub(super) fn clear_pickup_work(&mut self) {
        self.pickup_waiters.clear();
        self.pickup_turn = None;
        self.ground_resume.clear();
        self.pickup_misses.clear();
        self.pickups.clear();
        self.deferred.clear();
        self.missed_pickup_this_tick = false;
    }

    /// A new tick: the budget is renewed and stale answers are forgotten.
    pub fn begin(&mut self, now: u64) {
        if self.now == now {
            return;
        }
        if now < self.now { self.clear_pickup_work(); }
        self.now = now;
        self.pickup_turn = self.pickup_waiters.pop_front();
        // Charge the reserved probe now, within the existing budget. A worker
        // that is no longer looking for a pickup loses its turn after one tick.
        self.spent = if self.pickup_turn.is_some() { 2 * SEARCH_COST } else { 0 };
        self.ground_resume.retain(|_, (_, until)| now < *until);
        self.pickups.clear();
        self.missed_pickup_this_tick = false;
        self.pickup_misses.retain(|_, (_, _, until)| now < *until);
        self.deferred.clear();
        self.seen.retain(|(_, subject, _), s| now >= s.at && now < s.at + subject.ttl(s.why.is_none()));
    }

    /// Whether `colonist` found `target` unreachable and nothing nearby changed since.
    pub fn blocks(&self, colonist: ColonistId, target: Pos) -> bool {
        let Some(&ability) = self.ability.get(&colonist) else { return false };
        [Subject::Site(target), Subject::Build(target)].into_iter().any(|subject| self.seen.get(&(colonist, subject, ability)).is_some_and(|s| s.why.is_some()))
    }

    pub(super) fn route_waits(&self, id: ColonistId) -> bool {
        self.deferred.iter().any(|(worker, _)| *worker == id)
    }

    fn take_pickup_turn(&mut self, id: ColonistId) -> bool {
        if self.pickup_turn == Some(id) {
            self.pickup_turn = None;
            return true;
        }
        if self.pickup_turn.is_some() || self.missed_pickup_this_tick || self.spent + 2 * SEARCH_COST > BUDGET {
            if !self.pickup_waiters.contains(&id) { self.pickup_waiters.push_back(id); }
            return false;
        }
        self.spent += 2 * SEARCH_COST;
        true
    }

    /// A block changed at `p`: every verdict near it is forgotten.
    pub fn touch(&mut self, p: Pos) {
        self.pickups.clear();
        self.pickup_misses.clear();
        if self.seen.is_empty() {
            return;
        }
        let near = |t: Vec3| (0..3).all(|k| (block_of(t)[k] - p[k]).abs() <= FORGET);
        self.seen.retain(|_, s| !near(s.to));
        self.told.retain(|t| !(0..3).all(|k| (t[k] - p[k]).abs() <= FORGET));
    }

    /// A monster that hurts someone ends the rest after a lost chase; one that has not moved is still left alone.
    fn rouse(&mut self, handle: u64) {
        let end = self.now + IGNORE_TICKS / 2;
        for ((_, h), (_, until)) in &mut self.gave_up {
            if *h == handle {
                *until = (*until).min(end);
            }
        }
    }

    fn ignores(&self, who: ColonistId, target: &Creature, from: Option<Vec3>) -> bool {
        self.gave_up.get(&(who, target.handle)).is_some_and(|(at, until)| {
            let resting = self.now + IGNORE_TICKS / 2 < *until && !from.is_some_and(|p| apart2(p, target.pos) < MOVED2);
            self.now < *until && (resting || apart2(*at, target.pos) < MOVED2)
        })
    }

    /// The answer for a walk this tick's budget cannot check: a way, as jobs have it, but not to a monster a full
    /// check found walled off, unless it is now right by the colonist.
    fn unchecked(&mut self, subject: Subject, from: Vec3, to: Vec3) -> bool {
        let Subject::Monster(handle) = subject else { return true };
        self.unjudged = true;
        !self.walled.contains(&handle) || apart2(from, to) < MOVED2
    }

    /// Whether an old answer still holds.
    fn holds(&self, subject: Subject, s: &Seen, from: Vec3, to: Vec3) -> bool {
        let moved = matches!(subject, Subject::Monster(_)) && (apart2(s.from, from) >= MOVED2 || apart2(s.to, to) >= MOVED2);
        self.now >= s.at && self.now < s.at + subject.ttl(s.why.is_none()) && !moved
    }
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Reachable,
    Unreachable(&'static str),
    /// Not decided: unloaded, too big an area, or out of budget.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pickup {
    Ready(Pos),
    Blocked,
    Deferred,
}

/// The cells a colonist could stand on while working on `target`.
fn stand_spots(probe: &mut Probe, target: Pos, spots: Spots) -> Vec<Pos> {
    let mut found = Vec::new();
    for dx in -spots.around..=spots.around {
        for dz in -spots.around..=spots.around {
            for dy in -spots.below..=spots.above {
                let feet = [target[0] + dx, target[1] + dy, target[2] + dz];
                let eye = f64::from(dy) + 1.62 - 0.5;
                if f64::from(dx * dx + dz * dz) + eye * eye <= spots.reach_sq && probe.standing(feet) {
                    found.push(feet);
                }
            }
        }
    }
    found
}

/// Whether a colonist at `at` can walk to a spot from which `target` is in reach.
pub fn verdict(probe: &mut Probe, at: Vec3, target: Pos, spots: Spots, traversal: Traversal) -> Verdict {
    let Some(start) = probe.start(at) else { return Verdict::Unknown };
    let spots = stand_spots(probe, target, spots);
    if spots.is_empty() {
        return Verdict::Unreachable("nothing to stand on within reach");
    }
    if spots.contains(&start) {
        return Verdict::Reachable;
    }
    let near = *spots.iter().min_by_key(|s| manhattan(**s, start)).expect("spots are not empty");
    let high = *spots.iter().max_by_key(|s| (s[1], std::cmp::Reverse(manhattan(**s, start)))).expect("spots are not empty");
    if probe.walkable(at, near, traversal) || probe.walkable(at, high, traversal) {
        return Verdict::Reachable;
    }
    match probe.region(&spots, REGION_CAP, traversal) {
        Some(area) if !area.contains(&start) => Verdict::Unreachable("walled off"),
        _ => Verdict::Unknown,
    }
}

/// Whether the colonist's own closed area is small and holds none of the spots: the walk from `target`'s side cannot
/// tell that on open ground.
fn shut_in(probe: &mut Probe, at: Vec3, target: Pos, spots: Spots, traversal: Traversal) -> bool {
    let Some(start) = probe.start(at) else { return false };
    let spots = stand_spots(probe, target, spots);
    probe.region(&[start], SHUT_IN_CAP, traversal).is_some_and(|area| !spots.iter().any(|s| area.contains(s)))
}

/// The per-pass reader of cells; unknown cells when the world does not describe walkable ones.
pub fn reader(w: &dyn World) -> impl Fn(Pos) -> Cell + '_ {
    move |p| w.walk_cell(p).unwrap_or(Cell::UNKNOWN)
}

impl Camp {
    /// The one reach check: cached per colonist and subject, charged to the tick's budget; no answer counts as a way.
    fn can_walk(&mut self, id: ColonistId, w: &dyn World, probe: &mut Probe, subject: Subject, target: Pos, to: Vec3) -> bool {
        let Some(from) = w.colonist_pos(id) else { return true };
        let ability = w.traversal(id);
        let r = &mut self.rt.reach;
        r.ability.insert(id, ability);
        if let Some(seen) = r.seen.get(&(id, subject, ability)) {
            if r.holds(subject, seen, from, to) {
                return seen.why.is_none();
            }
        }
        let bounded = self.rt.rules.task_queue;
        // Reserve both possible searches, all five load samples and at least
        // one new probe cell. Prior pickup reservations already count in spent.
        if bounded && r.spent + 2 * SEARCH_COST + 5 >= BUDGET { return r.unchecked(subject, from, to); }
        let a = subject.spots().around;
        let loaded = [[0, 0], [a, a], [-a, -a], [a, -a], [-a, a]]
            .iter()
            .all(|d| {
                if bounded { r.spent += 1; }
                let p = [target[0] + d[0], target[1], target[2] + d[1]];
                w.walk_cell(p).is_some() && !matches!(w.block(p), super::BlockView::Unloaded)
            });
        if !loaded {
            return true;
        }
        if r.spent >= BUDGET {
            return r.unchecked(subject, from, to);
        }
        let before = probe.reads();
        let spots = match subject {
            Subject::Site(p) if self.rt.road.route.contains(&p) => BURIED,
            _ => subject.spots(),
        };
        let monster = matches!(subject, Subject::Monster(_));
        let check = |p: &mut Probe| match verdict(p, from, target, spots, ability) {
            Verdict::Unknown if monster && shut_in(p, from, target, spots, ability) => Verdict::Unreachable("shut in"),
            v => v,
        };
        let answer = if bounded {
            probe.with_read_budget(BUDGET - r.spent - 2 * SEARCH_COST, check)
        } else {
            Some(check(probe))
        };
        r.spent += probe.reads() - before + 2 * SEARCH_COST;
        let Some(answer) = answer else { return r.unchecked(subject, from, to) };
        if r.seen.len() >= CACHE_MAX {
            r.seen.clear();
        }
        let why = match answer {
            Verdict::Unreachable(why) => Some(why),
            _ => None,
        };
        r.seen.insert((id, subject, ability), Seen { from, to, at: r.now, why });
        if let (Some(why), Subject::Site(site) | Subject::Build(site)) = (why, subject) {
            let now = r.now;
            self.tell_unreachable(site, why, now);
        }
        why.is_none()
    }

    /// Says once, with the place and the reason, that nobody can walk to `target`.
    fn tell_unreachable(&mut self, target: Pos, why: &str, now: u64) {
        let all = self.colonists.iter().all(|c| self.rt.reach.blocks(c.id, target));
        if all && self.rt.reach.told.insert(target) {
            let note = format!("t={now} nobody can reach {target:?}: {why}");
            if self.rt.fails.len() >= 12 {
                self.rt.fails.remove(0);
            }
            self.rt.fails.push(note.clone());
            log::warn!("foundry: {}: {note}", self.name);
        }
    }

    /// Looks at `target` for colonist `i`, remembering an unreachable one. True unless proven unreachable.
    pub(crate) fn reach_check(&mut self, i: usize, w: &dyn World, now: u64, probe: &mut Probe, target: Pos) -> bool {
        self.rt.reach.now = now;
        let id = self.colonists[i].id;
        self.can_walk(id, w, probe, Subject::Site(target), target, centre(target))
    }

    /// [`Camp::reach_check`] for a job's site: building work counts every stand spot it can be done from.
    pub(crate) fn reach_job(&mut self, i: usize, w: &dyn World, now: u64, probe: &mut Probe, job: &Job) -> bool {
        self.rt.reach.now = now;
        let id = self.colonists[i].id;
        let building = matches!(job.detail, Detail::Place { .. } | Detail::Clear { .. } | Detail::Turn { .. });
        let subject = if building { Subject::Build(job.at) } else { Subject::Site(job.at) };
        self.can_walk(id, w, probe, subject, job.at, centre(job.at))
    }

    /// Every builder who could place it has found no way to `pos`.
    pub(crate) fn no_builder_reaches(&self, claimed: Option<ColonistId>, pos: Pos) -> bool {
        let mut builders = self.colonists.iter().filter(|c| claimed.map_or_else(|| c.priorities.get(Work::Build).is_some(), |b| b == c.id)).peekable();
        builders.peek().is_some() && builders.all(|c| self.rt.reach.blocks(c.id, pos))
    }

    /// Whether the check applies to `job`: fights and fires walk wherever their target is.
    fn checks_reach(job: &Job) -> bool {
        !matches!(job.key, JobKey::Defend { .. }) && !super::fire_fighting::is_fire_work(&job.key)
    }

    /// A path down need not work in reverse. Find a spot within actual pickup
    /// range and check the onward leg before committing to either walk.
    fn pickup_route(&mut self, i: usize, w: &dyn World, handle: u64, near: Pos, dest: Pos) -> Pickup {
        let id = self.colonists[i].id;
        let Some(from) = w.colonist_pos(id) else { return Pickup::Blocked };
        let Some(at) = w.loose_position(handle, near).filter(|p| block_of(*p) == near) else { return Pickup::Blocked };
        let ability = w.traversal(id);
        let key = (id, handle, dest, ability);
        let reach = &mut self.rt.reach;
        if let Some(&(start, target, stand)) = reach.pickups.get(&key) {
            if start == from && target == at { return Pickup::Ready(stand); }
        }
        if let Some(&(start, target, _)) = reach.pickup_misses.get(&key) {
            if start == from && target == at { return Pickup::Blocked; }
        }
        // A failed return search can visit both entire frontiers. Spread clusters
        // of inaccessible stacks across ticks while keeping higher priorities.
        if !reach.take_pickup_turn(id) { return Pickup::Deferred; }
        let read = |p| super::escape::base(w, p);
        let (stand, incomplete) = super::pathing::pickup_spot(&read, from, at, dest, ability);
        let Some(stand) = stand else {
            reach.missed_pickup_this_tick = true;
            let retry = if incomplete { super::camp::PLAN_EVERY } else { FRESH };
            reach.pickup_misses.insert(key, (from, at, reach.now + retry));
            return Pickup::Blocked;
        };
        reach.pickups.insert(key, (from, at, stand));
        Pickup::Ready(stand)
    }

    /// Like `pickup_route`, but only with probe budget to spare: an extra stack never queues for a turn.
    pub(super) fn spare_pickup(&mut self, i: usize, w: &dyn World, handle: u64, near: Pos, dest: Pos) -> Option<Pos> {
        let r = &self.rt.reach;
        if r.pickup_turn.is_some() || r.missed_pickup_this_tick || r.spent + 2 * SEARCH_COST > BUDGET {
            return None;
        }
        match self.pickup_route(i, w, handle, near, dest) {
            Pickup::Ready(at) => Some(at),
            _ => None,
        }
    }

    fn collection_route(&mut self, i: usize, w: &dyn World, job: &Job) -> Pickup {
        let (JobKey::Collect { handle }, super::jobs::Detail::Collect { item }) = (&job.key, &job.detail) else { return Pickup::Blocked };
        let Some(store) = self.deposit_dest(item, self.center, &[]) else { return Pickup::Blocked };
        self.pickup_route(i, w, *handle, job.at, store)
    }

    /// A nearer stack can sit at the bottom of a shaft. Try the next eligible
    /// one, preserving progress if this tick cannot pay for another route check.
    pub(super) fn ground_for_job(&mut self, i: usize, w: &dyn World, job: &Job, item: &str, near: Pos,
        max: u32, dest: Pos, now: u64) -> Result<Option<super::Loose>, super::Reason> {
        if !self.rt.rules.task_queue || !matches!(job.key, JobKey::Place { .. } | JobKey::Fill { .. } | JobKey::Deliver { .. }) {
            return Ok(self.ground_source(w, item, near, max));
        }
        let mut stacks = self.with_ground(w, |all| all.iter().filter(|l| l.item == item && l.count <= max && !self.hides(block_of(l.pos), item)).cloned().collect::<Vec<_>>());
        if stacks.is_empty() { return Ok(None); }
        stacks.sort_by_key(|l| (manhattan(block_of(l.pos), near), l.handle));
        let id = self.colonists[i].id;
        let key = (id, job.key.clone());
        let first = self.rt.reach.ground_resume.remove(&key)
            .and_then(|(handle, _)| stacks.iter().position(|l| l.handle == handle)).unwrap_or(0);
        for l in stacks.into_iter().skip(first) {
            match self.pickup_route(i, w, l.handle, block_of(l.pos), dest) {
                Pickup::Ready(_) => return Ok(Some(l)),
                // Neither a partial approach nor an unreachable destination is
                // safe. A later stack can still have a complete, cheaper route.
                Pickup::Blocked => continue,
                Pickup::Deferred => {
                    self.rt.reach.ground_resume.insert(key.clone(), (l.handle, now + FRESH));
                    self.rt.reach.deferred.insert(key);
                    return Err(super::Reason::NoPath);
                }
            }
        }
        self.rt.retry_after.entry(id).or_default().insert(job.key.clone(), now + super::camp::PLAN_EVERY);
        Err(super::Reason::NoPath)
    }

    /// Check ground sources too, before creating any reservations for the task.
    pub(super) fn pickup_stages(&mut self, i: usize, w: &dyn World, job: &Job, stages: &mut [super::jobs::Stage], now: u64) -> Result<(), super::Reason> {
        if !matches!(job.key, JobKey::Collect { .. } | JobKey::Place { .. } | JobKey::Fill { .. } | JobKey::Deliver { .. }) { return Ok(()); }
        let id = self.colonists[i].id;
        for idx in 0..stages.len() {
            let super::jobs::Action::PickUp { handle } = stages[idx].action else { continue };
            let route = match stages.get(idx + 1) {
                Some(next) => self.pickup_route(i, w, handle, stages[idx].at, next.at),
                None => self.collection_route(i, w, job),
            };
            match route {
                Pickup::Ready(at) => stages[idx].at = at,
                Pickup::Blocked => {
                    self.rt.retry_after.entry(id).or_default().insert(job.key.clone(), now + 40);
                    return Err(super::Reason::NoPath);
                }
                Pickup::Deferred => {
                    self.rt.reach.deferred.insert((id,job.key.clone()));
                    return Err(super::Reason::NoPath);
                }
            }
        }
        Ok(())
    }

    /// The best open job colonist `i` can walk to: an unreachable one is remembered and the next is taken at once.
    pub(crate) fn choose_reachable(&mut self, i: usize, w: &dyn World, now: u64, probe: &mut Probe) -> Option<Job> {
        let mut skipped = None;
        for _ in 0..TRIES {
            let Some(job) = self.choose(i, w) else { break };
            if self.rt.rules.task_queue && matches!(job.key, JobKey::Collect { .. }) {
                // A deferred higher priority job still outranks queued work. Dispatch
                // will retry its check without marking either the job or site blocked.
                let id = self.colonists[i].id;
                match self.collection_route(i, w, &job) {
                    Pickup::Ready(_) => return Some(job),
                    Pickup::Deferred => {
                        self.rt.reach.deferred.insert((id, job.key.clone()));
                        return Some(job);
                    }
                    Pickup::Blocked => {}
                }
                self.rt.retry_after.entry(id).or_default().insert(job.key, now + 40);
                skipped = Some(job.at);
                continue;
            }
            // A fight goes only to one that can walk or shoot to it.
            if let JobKey::Defend { target } = job.key {
                let threat = self.rt.threats.iter().find(|t| t.handle == target).cloned();
                if threat.is_none_or(|t| self.reach_of(i, w, probe, &t) == Reach::Fight) {
                    return Some(job);
                }
            } else if !Self::checks_reach(&job) || self.reach_job(i, w, now, probe, &job) {
                return Some(job);
            }
            skipped = Some(job.at);
        }
        if let Some(at) = skipped {
            self.colonists[i].status = super::Line::new("status.foundry_settlements.no_reach", "Cannot reach %s %s %s").with(at[0]).with(at[1]).with(at[2]);
        }
        None
    }

    /// Looks at the stores nearest to colonist `i`, so the pick of a chest goes to one it can walk to.
    pub(crate) fn prime_stores(&mut self, i: usize, w: &dyn World, now: u64, probe: &mut Probe) {
        let Some(here) = w.colonist_pos(self.colonists[i].id).map(block_of) else { return };
        let mut stores: Vec<Pos> = self.rt.stockpiles.iter().copied().collect();
        stores.sort_by_key(|p| manhattan(*p, here));
        for p in stores.into_iter().take(STORES) {
            self.reach_check(i, w, now, probe, p);
        }
    }

    /// A colonist was hurt by `by` (a creature type id).
    pub(crate) fn note_hit(&mut self, victim: ColonistId, by: &str, now: u64) {
        self.rt.reach.hits.retain(|(_, _, at)| now < at + HIT_TICKS && now >= *at);
        self.rt.reach.hits.push((victim, by.to_owned(), now));
    }

    fn hurts_someone(&self, w: &dyn World, t: &Creature) -> bool {
        let r = &self.rt.reach;
        r.hits.iter().any(|(who, kind, at)| {
            *kind == t.kind && r.now < at + HIT_TICKS && w.colonist_pos(*who).is_some_and(|p| apart2(p, t.pos) <= HIT_NEAR * HIT_NEAR)
        })
    }

    /// Whether colonist `i` has given up on `t` and it has not moved since.
    pub(crate) fn chase_ignored(&self, who: ColonistId, handle: u64) -> bool {
        self.rt.threats.iter().find(|t| t.handle == handle).is_some_and(|t| self.rt.reach.ignores(who, t, None))
    }

    /// Colonist `i` stops chasing `target` at `at`.
    pub(crate) fn give_up_chase(&mut self, i: usize, w: &mut dyn World, target: u64, at: Vec3, now: u64) {
        let id = self.colonists[i].id;
        self.rt.reach.gave_up.insert((id, target), (at, now + IGNORE_TICKS));
        if let Some(ai) = &mut self.ai { ai.lost_fight(id); }
        w.stop(id);
        self.abort(i);
        self.colonists[i].status = super::camp::idle();
    }

    pub(super) fn shootable(&self, i: usize, w: &dyn World, t: &Creature) -> bool {
        let c = &self.colonists[i];
        let Some(pos) = w.colonist_pos(c.id) else { return false };
        !self.warded(i, self.rt.last_tick.unwrap_or(0))
            && super::ranged::weapon_for(w, c.id, &c.body, super::hand_use::threshold(&self.rt.rules)).is_some()
            && (w.crossbow_loaded(c.id) || w.ranged_ammo(c.id).is_some())
            && apart2(pos, t.pos) <= SHOOT_RANGE * SHOOT_RANGE
            && w.sees(c.id, t.handle)
    }

    /// What colonist `i` does about threat `t`, kept for the job board: one with no way does not take the fight.
    pub(crate) fn reach_of(&mut self, i: usize, w: &dyn World, probe: &mut Probe, t: &Creature) -> Reach {
        let reach = self.judge_reach(i, w, probe, t);
        let key = (self.colonists[i].id, t.handle);
        if reach == Reach::Fight {
            self.rt.reach.no_way.remove(&key);
        } else {
            self.rt.reach.no_way.insert(key, self.rt.reach.now + MONSTER_TICKS);
        }
        reach
    }

    /// Whether `who` could not fight the monster when last asked.
    pub(crate) fn no_way_to(&self, who: ColonistId, handle: u64) -> bool {
        self.rt.reach.no_way.get(&(who, handle)).is_some_and(|until| self.rt.reach.now < *until)
    }

    fn judge_reach(&mut self, i: usize, w: &dyn World, probe: &mut Probe, t: &Creature) -> Reach {
        let id = self.colonists[i].id;
        let stay = if self.hurts_someone(w, t) {
            self.rt.reach.rouse(t.handle);
            Reach::Cover
        } else {
            Reach::Ignore
        };
        // One it can shoot needs no walk, given up or not.
        if self.shootable(i, w, t) {
            return Reach::Fight;
        }
        if self.rt.reach.ignores(id, t, w.colonist_pos(id)) {
            return stay;
        }
        if self.can_walk(id, w, probe, Subject::Monster(t.handle), block_of(t.pos), t.pos) { Reach::Fight } else { stay }
    }

    /// The colonists whose answer counts for a threat at `at`: guards first, then the nearest willing to fight.
    fn askers(&self, w: &dyn World, at: Vec3) -> Vec<usize> {
        // Sorted by (unwilling, not a guard, distance).
        let mut crew: Vec<(bool, bool, f64, usize)> = self.colonists.iter().enumerate()
            .filter_map(|(i, c)| {
                let p = w.colonist_pos(c.id)?;
                let fights = c.on_caravan.is_none() && !self.rt.downed.contains(&c.id) && self.response_of(c) == super::hostility::Response::Attack;
                Some((!fights, !c.guards(), apart2(p, at), i))
            })
            .collect();
        crew.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then_with(|| a.2.total_cmp(&b.2)));
        // With nobody willing, one still says whether there is cause for alarm.
        let willing = crew.iter().take_while(|c| !c.0).count();
        crew.into_iter().take(willing.clamp(1, ASKED)).map(|c| c.3).collect()
    }

    /// After a threat scan: forgets stale answers and marks the threats the colony cannot answer.
    pub(crate) fn refresh_reach(&mut self, w: &dyn World) {
        let now = self.rt.reach.now;
        self.rt.reach.gave_up.retain(|_, (_, until)| now < *until);
        self.rt.reach.no_way.retain(|_, until| now < *until);
        self.rt.reach.hits.retain(|(_, _, at)| now < at + HIT_TICKS && now >= *at);
        let read = reader(w);
        let mut probe = Probe::new(&read);
        // The unjudged first, then those with a way; the walled-off take turns at what is left of the budget.
        let mut threats = self.rt.threats.clone();
        let rank = |r: &ReachRt, h: u64| if r.walled.contains(&h) { 2 } else { u8::from(r.open.contains(&h)) };
        threats.sort_by_key(|t| rank(&self.rt.reach, t.handle));
        let walls = threats.iter().filter(|t| self.rt.reach.walled.contains(&t.handle)).count();
        if walls > 1 {
            let first = threats.len() - walls;
            threats[first..].rotate_left((now / THREAT_EVERY) as usize % walls);
        }
        let (mut blocked, mut harmless) = (HashSet::new(), HashSet::new());
        let (mut open, mut walled) = (HashSet::new(), HashSet::new());
        for t in &threats {
            // One colonist's walled room or lost chase does not speak for the others.
            let (mut answer, mut unsure) = (None, false);
            for i in self.askers(w, t.pos) {
                self.rt.reach.unjudged = false;
                let reach = self.reach_of(i, w, &mut probe, t);
                if self.rt.reach.unjudged {
                    unsure = true;
                    continue;
                }
                answer = Some(reach);
                if reach == Reach::Fight {
                    break;
                }
            }
            let h = t.handle;
            if answer == Some(Reach::Fight) || unsure && self.rt.reach.open.contains(&h) {
                open.insert(h);
                continue;
            }
            // Not every asker could be checked: no fight job until one is, and what was known stays.
            let known = if unsure { self.rt.reach.walled.contains(&h) } else { answer.is_some() };
            if !unsure && answer.is_none() {
                continue;
            }
            blocked.insert(h);
            if known {
                walled.insert(h);
                if !self.hurts_someone(w, t) {
                    harmless.insert(h);
                }
            }
        }
        self.rt.reach.blocked = blocked;
        self.rt.reach.harmless = harmless;
        self.rt.reach.open = open;
        self.rt.reach.walled = walled;
    }
}
