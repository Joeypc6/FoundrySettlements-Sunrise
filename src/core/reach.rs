//! #670, #674: one reach check, a cached and budgeted walk to a stand spot, decides both which monsters get fought and which jobs, chests and meals are taken.

use std::collections::{HashMap, HashSet};

use super::camp::{block_of, Camp};
use super::jobs::{Job, JobKey};
use super::pathing::{Cell, Probe, Traversal};
use super::{manhattan, ColonistId, Creature, Pos, Vec3, World};

/// Ticks without gaining ground before a melee chase ends.
pub const GIVE_UP_TICKS: u64 = 60;
/// How long a given-up monster stays ignored while it stays where it was.
const IGNORE_TICKS: u64 = 1200;
/// Cells read and path searches paid per tick, over all colonists and monsters; past it a target is taken as reachable.
pub const BUDGET: usize = 24_000;
/// What one A* search is charged: its visited-cell limit.
const SEARCH_COST: usize = 2_000;
/// Largest walkable area scanned around a target before the check gives up and lets the walk decide.
const REGION_CAP: usize = 1_500;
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
/// Stores looked at per colonist and pass.
const STORES: usize = 4;
/// A monster that hurt someone this recently counts, reachable or not.
const HIT_TICKS: u64 = 200;
const HIT_NEAR: f64 = 24.0;
const SHOOT_RANGE: f64 = 30.0;
/// Squared blocks a monster or colonist may move before an old answer is dropped.
const MOVED2: f64 = 9.0;

/// Where a colonist may stand while it works on or fights a target: around it horizontally and below it, above it one block, within `reach_sq` of the eyes.
#[derive(Clone, Copy, Debug)]
pub struct Spots {
    around: i32,
    below: i32,
    reach_sq: f64,
}

/// Placing, digging, hauling: a block's reach.
pub const WORK: Spots = Spots { around: 4, below: 4, reach_sq: 4.5 * 4.5 };
/// A blow: next to the monster.
pub const MELEE: Spots = Spots { around: 2, below: 2, reach_sq: 2.5 * 2.5 };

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
    Monster(u64),
}

impl Subject {
    fn spots(self) -> Spots {
        match self {
            Subject::Site(_) => WORK,
            Subject::Monster(_) => MELEE,
        }
    }

    fn ttl(self, reachable: bool) -> u64 {
        match self {
            Subject::Site(_) if reachable => FRESH,
            Subject::Site(_) => RECHECK,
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

/// Runtime only.
#[derive(Clone, Debug, Default)]
pub struct ReachRt {
    pub now: u64,
    spent: usize,
    /// What each colonist could cross when last asked, so `blocks` reads the matching answer.
    ability: HashMap<ColonistId, Traversal>,
    seen: HashMap<(ColonistId, Subject, Traversal), Seen>,
    told: HashSet<Pos>,
    gave_up: HashMap<(ColonistId, u64), (Vec3, u64)>,
    hits: Vec<(ColonistId, String, u64)>,
    /// Threats the colony's nearest colonist neither reaches nor shoots: no fight job for them.
    pub blocked: HashSet<u64>,
    /// Those of them that also hurt nobody: no alarm either.
    pub harmless: HashSet<u64>,
}

fn apart2(a: Vec3, b: Vec3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum()
}

fn centre(p: Pos) -> Vec3 {
    [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]
}

impl ReachRt {
    /// A new tick: the budget is renewed and stale answers are forgotten.
    pub fn begin(&mut self, now: u64) {
        if self.now == now {
            return;
        }
        self.now = now;
        self.spent = 0;
        self.seen.retain(|(_, subject, _), s| now >= s.at && now < s.at + subject.ttl(s.why.is_none()));
    }

    /// Whether `colonist` found `target` unreachable and nothing nearby changed since.
    pub fn blocks(&self, colonist: ColonistId, target: Pos) -> bool {
        let Some(&ability) = self.ability.get(&colonist) else { return false };
        self.seen.get(&(colonist, Subject::Site(target), ability)).is_some_and(|s| s.why.is_some())
    }

    /// A block changed at `p`: every verdict near it is forgotten.
    pub fn touch(&mut self, p: Pos) {
        if self.seen.is_empty() {
            return;
        }
        let near = |t: Vec3| (0..3).all(|k| (block_of(t)[k] - p[k]).abs() <= FORGET);
        self.seen.retain(|_, s| !near(s.to));
        self.told.retain(|t| !(0..3).all(|k| (t[k] - p[k]).abs() <= FORGET));
    }

    fn ignores(&self, who: ColonistId, target: &Creature) -> bool {
        self.gave_up.get(&(who, target.handle)).is_some_and(|(at, until)| self.now < *until && apart2(*at, target.pos) < MOVED2)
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

/// The cells a colonist could stand on while working on `target`.
fn stand_spots(probe: &mut Probe, target: Pos, spots: Spots) -> Vec<Pos> {
    let mut found = Vec::new();
    for dx in -spots.around..=spots.around {
        for dz in -spots.around..=spots.around {
            for dy in -spots.below..=1 {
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
        let a = subject.spots().around;
        let loaded = [[0, 0], [a, a], [-a, -a], [a, -a], [-a, a]]
            .iter()
            .all(|d| w.walk_cell([target[0] + d[0], target[1], target[2] + d[1]]).is_some() && !matches!(w.block([target[0] + d[0], target[1], target[2] + d[1]]), super::BlockView::Unloaded));
        if !loaded || r.spent >= BUDGET {
            return true;
        }
        let before = probe.reads();
        let answer = verdict(probe, from, target, subject.spots(), ability);
        r.spent += probe.reads().saturating_sub(before) + 2 * SEARCH_COST;
        if r.seen.len() >= CACHE_MAX {
            r.seen.clear();
        }
        let why = match answer {
            Verdict::Unreachable(why) => Some(why),
            _ => None,
        };
        r.seen.insert((id, subject, ability), Seen { from, to, at: r.now, why });
        if let (Some(why), Subject::Site(site)) = (why, subject) {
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

    /// Whether the check applies to `job`: fights and fires walk wherever their target is.
    fn checks_reach(job: &Job) -> bool {
        !matches!(job.key, JobKey::Defend { .. }) && !super::fire_fighting::is_fire_work(&job.key)
    }

    /// The best open job colonist `i` can walk to: an unreachable one is remembered and the next is taken at once.
    pub(crate) fn choose_reachable(&mut self, i: usize, w: &dyn World, now: u64, probe: &mut Probe) -> Option<Job> {
        let mut skipped = None;
        for _ in 0..TRIES {
            let Some(job) = self.choose(i, w) else { break };
            if !Self::checks_reach(&job) || self.reach_check(i, w, now, probe, job.at) {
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
        self.rt.threats.iter().find(|t| t.handle == handle).is_some_and(|t| self.rt.reach.ignores(who, t))
    }

    /// Colonist `i` stops chasing `target` at `at`.
    pub(crate) fn give_up_chase(&mut self, i: usize, w: &mut dyn World, target: u64, at: Vec3, now: u64) {
        let id = self.colonists[i].id;
        self.rt.reach.gave_up.insert((id, target), (at, now + IGNORE_TICKS));
        w.stop(id);
        self.abort(i);
        self.colonists[i].status = super::camp::idle();
    }

    pub(super) fn shootable(&self, i: usize, w: &dyn World, t: &Creature) -> bool {
        let c = &self.colonists[i];
        let Some(pos) = w.colonist_pos(c.id) else { return false };
        super::ranged::weapon_for(w, c.id, &c.body, super::hand_use::threshold(&self.rt.rules)).is_some()
            && (w.crossbow_loaded(c.id) || w.ranged_ammo(c.id).is_some())
            && apart2(pos, t.pos) <= SHOOT_RANGE * SHOOT_RANGE
            && w.sees(c.id, t.handle)
    }

    /// What colonist `i` does about threat `t`.
    pub(crate) fn reach_of(&mut self, i: usize, w: &dyn World, probe: &mut Probe, t: &Creature) -> Reach {
        let id = self.colonists[i].id;
        let stay = if self.hurts_someone(w, t) { Reach::Cover } else { Reach::Ignore };
        if self.rt.reach.ignores(id, t) {
            return stay;
        }
        if self.shootable(i, w, t) || self.can_walk(id, w, probe, Subject::Monster(t.handle), block_of(t.pos), t.pos) { Reach::Fight } else { stay }
    }

    /// After a threat scan: forgets stale answers and marks the threats the colony cannot answer.
    pub(crate) fn refresh_reach(&mut self, w: &dyn World) {
        let now = self.rt.reach.now;
        self.rt.reach.gave_up.retain(|_, (_, until)| now < *until);
        self.rt.reach.hits.retain(|(_, _, at)| now < at + HIT_TICKS && now >= *at);
        let read = reader(w);
        let mut probe = Probe::new(&read);
        let threats = self.rt.threats.clone();
        let (mut blocked, mut harmless) = (HashSet::new(), HashSet::new());
        for t in &threats {
            let nearest = (0..self.colonists.len())
                .filter_map(|i| w.colonist_pos(self.colonists[i].id).map(|p| (i, apart2(p, t.pos))))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i);
            match nearest.map(|i| self.reach_of(i, w, &mut probe, t)) {
                Some(Reach::Ignore) => {
                    blocked.insert(t.handle);
                    harmless.insert(t.handle);
                }
                Some(Reach::Cover) => {
                    blocked.insert(t.handle);
                }
                _ => {}
            }
        }
        self.rt.reach.blocked = blocked;
        self.rt.reach.harmless = harmless;
    }
}
