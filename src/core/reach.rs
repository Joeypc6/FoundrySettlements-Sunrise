//! #674: a job or a store is taken only when a stand spot in reach of it can be walked to.

use std::collections::{HashMap, HashSet};

use super::camp::Camp;
use super::jobs::{Job, JobKey};
use super::pathing::{Cell, Probe};
use super::camp::block_of;
use super::{manhattan, ColonistId, Pos, World};

/// Cells read and path searches paid per tick, over all colonists; past it a target is taken as before.
pub const BUDGET: usize = 24_000;
/// What one A* search is charged: its visited-cell limit.
const SEARCH_COST: usize = 2_000;
/// Largest walkable area scanned around a target before the check gives up and lets the walk decide.
const REGION_CAP: usize = 1_500;
/// A block change this near a target (in each axis) makes its verdicts stale.
const FORGET: i32 = 12;
/// Verdicts are redone after this long even with no block change nearby (a far door, a moved colonist).
const RECHECK: u64 = 6_000;
/// A target found reachable (or undecided) is not looked at again for this long.
const FRESH: u64 = 400;
/// Jobs one colonist may skip in a single pass.
const TRIES: usize = 8;
/// Stores looked at per colonist and pass.
const STORES: usize = 4;
/// Stand spots lie this far around the target, horizontally and below it; above it one block.
const AROUND: i32 = 4;
const BELOW: i32 = 4;
/// Squared distance from a standing colonist's eyes to the target's middle that is still in reach.
const REACH_SQ: f64 = 4.5 * 4.5;

/// What the camp remembers about targets nobody could walk to.
#[derive(Clone, Debug, Default)]
pub struct Reach {
    blocked: HashMap<(ColonistId, Pos), (u64, &'static str)>,
    told: HashSet<Pos>,
    fresh: HashMap<(ColonistId, Pos), u64>,
    tick: u64,
    spent: usize,
}

impl Reach {
    /// Whether `colonist` found `target` unreachable and nothing nearby changed since.
    pub fn blocks(&self, colonist: ColonistId, target: Pos) -> bool {
        self.blocked.contains_key(&(colonist, target))
    }

    /// A block changed at `p`: every verdict near it is forgotten.
    pub fn touch(&mut self, p: Pos) {
        if self.blocked.is_empty() && self.fresh.is_empty() {
            return;
        }
        let near = |t: &Pos| (0..3).all(|k| (t[k] - p[k]).abs() <= FORGET);
        self.blocked.retain(|(_, t), _| !near(t));
        self.fresh.retain(|(_, t), _| !near(t));
        self.told.retain(|t| !near(t));
    }

    fn begin(&mut self, now: u64) {
        if self.tick != now {
            self.tick = now;
            self.spent = 0;
            self.blocked.retain(|_, (since, _)| now < *since + RECHECK);
            self.fresh.retain(|_, since| now < *since + FRESH);
        }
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
fn stand_spots(probe: &mut Probe, target: Pos) -> Vec<Pos> {
    let mut spots = Vec::new();
    for dx in -AROUND..=AROUND {
        for dz in -AROUND..=AROUND {
            for dy in -BELOW..=1 {
                let feet = [target[0] + dx, target[1] + dy, target[2] + dz];
                let eye = f64::from(dy) + 1.62 - 0.5;
                if f64::from(dx * dx + dz * dz) + eye * eye <= REACH_SQ && probe.standing(feet) {
                    spots.push(feet);
                }
            }
        }
    }
    spots
}

/// Whether a colonist at `at` can walk to a spot from which `target` is in reach.
pub fn verdict(probe: &mut Probe, at: super::Vec3, target: Pos) -> Verdict {
    let Some(start) = probe.start(at) else { return Verdict::Unknown };
    let spots = stand_spots(probe, target);
    if spots.is_empty() {
        return Verdict::Unreachable("nothing to stand on within reach");
    }
    if spots.contains(&start) {
        return Verdict::Reachable;
    }
    let near = *spots.iter().min_by_key(|s| manhattan(**s, start)).expect("spots are not empty");
    let high = *spots.iter().max_by_key(|s| (s[1], std::cmp::Reverse(manhattan(**s, start)))).expect("spots are not empty");
    if probe.walkable(at, near) || probe.walkable(at, high) {
        return Verdict::Reachable;
    }
    match probe.region(&spots, REGION_CAP) {
        Some(area) if !area.contains(&start) => Verdict::Unreachable("walled off"),
        _ => Verdict::Unknown,
    }
}

/// The per-pass reader of cells; `None` when the world does not describe walkable cells.
pub fn reader(w: &dyn World) -> impl Fn(Pos) -> Cell + '_ {
    move |p| w.walk_cell(p).unwrap_or(Cell::UNKNOWN)
}

impl Camp {
    /// Whether the check applies to `job`: fights and fires walk wherever their target is.
    fn checks_reach(job: &Job) -> bool {
        !matches!(job.key, JobKey::Defend { .. }) && !super::fire_fighting::is_fire_work(&job.key)
    }

    /// Looks at `target` for colonist `i`, remembering an unreachable one. True unless proven unreachable.
    pub(crate) fn reach_check(&mut self, i: usize, w: &dyn World, now: u64, probe: &mut Probe, target: Pos) -> bool {
        let id = self.colonists[i].id;
        self.rt.reach.begin(now);
        if self.rt.reach.blocks(id, target) {
            return false;
        }
        if self.rt.reach.fresh.contains_key(&(id, target)) {
            return true;
        }
        let Some(at) = w.colonist_pos(id) else { return true };
        let loaded = [[0, 0], [AROUND, AROUND], [-AROUND, -AROUND], [AROUND, -AROUND], [-AROUND, AROUND]]
            .iter()
            .all(|d| w.walk_cell([target[0] + d[0], target[1], target[2] + d[1]]).is_some() && !matches!(w.block([target[0] + d[0], target[1], target[2] + d[1]]), super::BlockView::Unloaded));
        if !loaded || self.rt.reach.spent >= BUDGET {
            return true;
        }
        let before = probe.reads();
        let verdict = verdict(probe, at, target);
        self.rt.reach.spent += probe.reads().saturating_sub(before) + 2 * SEARCH_COST;
        match verdict {
            Verdict::Unreachable(why) => {
                self.rt.reach.blocked.insert((id, target), (now, why));
                self.tell_unreachable(target, why, now);
                false
            }
            _ => {
                self.rt.reach.fresh.insert((id, target), now);
                true
            }
        }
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
}
