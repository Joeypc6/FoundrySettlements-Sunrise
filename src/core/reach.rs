//! Fights start only against monsters a colonist can walk to or shoot, and a lost chase is given up (#670).

use super::camp::{Camp, block_of};
use super::{ColonistId, Creature, Pos, Vec3, World};
use std::collections::{HashMap, HashSet};

/// Ticks without gaining ground before a melee chase ends.
pub const GIVE_UP_TICKS: u64 = 60;
/// How long a given-up monster stays ignored while it stays where it was.
const IGNORE_TICKS: u64 = 1200;
const CACHE_TICKS: u64 = 100;
const CACHE_MAX: usize = 512;
/// Path searches one threat scan may start; the rest assume a way (the chase gives up if there is none).
const SEARCHES_PER_SCAN: u32 = 8;
/// A monster that hurt someone this recently counts, reachable or not.
const HIT_TICKS: u64 = 200;
const HIT_NEAR: f64 = 24.0;
const SHOOT_RANGE: f64 = 30.0;
/// Squared blocks a monster or colonist may move before an old answer is dropped.
const MOVED2: f64 = 9.0;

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

#[derive(Clone, Debug)]
struct Seen {
    from: Vec3,
    to: Vec3,
    at: u64,
    walkable: bool,
}

/// Runtime only.
#[derive(Clone, Debug, Default)]
pub struct ReachRt {
    pub now: u64,
    budget: u32,
    walk: HashMap<(ColonistId, u64), Seen>,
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

impl ReachRt {
    fn ignores(&self, who: ColonistId, target: &Creature) -> bool {
        self.gave_up.get(&(who, target.handle)).is_some_and(|(at, until)| self.now < *until && apart2(*at, target.pos) < MOVED2)
    }
}

impl Camp {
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

    fn shootable(&self, i: usize, w: &dyn World, t: &Creature) -> bool {
        let c = &self.colonists[i];
        let Some(pos) = w.colonist_pos(c.id) else { return false };
        super::ranged::weapon_for(w, c.id, &c.body, super::hand_use::threshold(&self.rt.rules)).is_some()
            && w.ranged_ammo(c.id).is_some()
            && apart2(pos, t.pos) <= SHOOT_RANGE * SHOOT_RANGE
            && w.sees(c.id, t.handle)
    }

    /// A cached, budgeted path check; no answer from the world counts as a way.
    fn walkable(&mut self, id: ColonistId, w: &dyn World, t: &Creature) -> bool {
        let Some(from) = w.colonist_pos(id) else { return true };
        let r = &mut self.rt.reach;
        if let Some(seen) = r.walk.get(&(id, t.handle)) {
            if r.now < seen.at + CACHE_TICKS && r.now >= seen.at && apart2(seen.from, from) < MOVED2 && apart2(seen.to, t.pos) < MOVED2 {
                return seen.walkable;
            }
        }
        if r.budget == 0 {
            return true;
        }
        let goal: Pos = block_of(t.pos);
        let Some(walkable) = w.walk_check(id, goal) else { return true };
        r.budget -= 1;
        if r.walk.len() >= CACHE_MAX {
            r.walk.clear();
        }
        r.walk.insert((id, t.handle), Seen { from, to: t.pos, at: r.now, walkable });
        walkable
    }

    /// What colonist `i` does about threat `t`.
    pub(crate) fn reach_of(&mut self, i: usize, w: &dyn World, t: &Creature) -> Reach {
        let id = self.colonists[i].id;
        let stay = if self.hurts_someone(w, t) { Reach::Cover } else { Reach::Ignore };
        if self.rt.reach.ignores(id, t) {
            return stay;
        }
        if self.shootable(i, w, t) || self.walkable(id, w, t) { Reach::Fight } else { stay }
    }

    /// After a threat scan: forgets stale answers and marks the threats the colony cannot answer.
    pub(crate) fn refresh_reach(&mut self, w: &dyn World) {
        let r = &mut self.rt.reach;
        let now = r.now;
        r.budget = SEARCHES_PER_SCAN;
        r.gave_up.retain(|_, (_, until)| now < *until);
        r.walk.retain(|_, s| now < s.at + CACHE_TICKS && now >= s.at);
        r.hits.retain(|(_, _, at)| now < at + HIT_TICKS && now >= *at);
        let threats = self.rt.threats.clone();
        let (mut blocked, mut harmless) = (HashSet::new(), HashSet::new());
        for t in &threats {
            let nearest = (0..self.colonists.len())
                .filter_map(|i| w.colonist_pos(self.colonists[i].id).map(|p| (i, apart2(p, t.pos))))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i);
            match nearest.map(|i| self.reach_of(i, w, t)) {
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
