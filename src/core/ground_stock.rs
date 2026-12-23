//! Items lying on a stockpile zone count as stock for build orders and can be fetched from there; a haul trip takes several ground stacks (#341).

use super::camp::{block_of, Camp, ZoneKind};
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::trip_load::TripLoad;
use super::{manhattan, people, Loose, World};

/// Stockpile zones and loose stacks looked at per scan, so a huge zone can't cost a tick.
const MAX_ZONES: usize = 8;
const MAX_RADIUS: i32 = 24;
const MAX_STACKS: usize = 256;
/// How far from the first stack another may lie and still join the trip.
const SAME_TRIP: u32 = 16;

impl Camp {
    /// The load colonist `i` hauls in one trip.
    pub(crate) fn haul_load(&self, i: usize, w: &dyn World) -> TripLoad {
        let level = self.colonists[i].skill(super::Work::Haul);
        let per_slot = people::carry(level) + if self.research.has("Logistics") { 8 } else { 0 };
        TripLoad::hauler(w.cargo_free_slots(self.colonists[i].id), per_slot)
    }

    /// Adds further ground stacks to a collect or ground-fed delivery trip, while slots last.
    pub(crate) fn more_ground(&mut self, i: usize, w: &dyn World, job: &Job, stages: &mut Vec<Stage>, extra: &mut Vec<JobKey>) {
        let Some(first) = stages.iter().position(|s| matches!(s.action, Action::PickUp { .. })) else { return };
        let Action::PickUp { handle } = stages[first].action else { return };
        let mut load = self.haul_load(i, w);
        // What a delivery still wants and where its put stage is; a collect takes anything.
        let (mut candidates, mut wanted, put, dest) = match &job.detail {
            Detail::Collect { item } => {
                let Some(store) = self.deposit_dest(item, self.center, &[]) else { return };
                let around = w.items(job.at, SAME_TRIP as i32);
                let Some(head) = around.iter().find(|l| l.handle == handle) else { return };
                load.take(head.count, w.max_stack(&head.item));
                (around, u32::MAX, None, store)
            }
            Detail::Deliver { item, count, to } => {
                // Only a delivery fed from the ground: a container-fed one has no pickup.
                let Some(put) = stages.iter().position(|s| matches!(&s.action, Action::Put { item: put, .. } if put == item)) else { return };
                let Action::Put { count: held, .. } = stages[put].action else { return };
                load.take(held, w.max_stack(item));
                let same = self.with_ground(w, |g| g.iter().filter(|l| l.item == *item).cloned().collect::<Vec<_>>());
                (same, count.saturating_sub(held), Some(put), *to)
            }
            _ => return,
        };
        let claimed = self.claimed_pickups();
        let start = stages[first].at;
        // A handler with no Haul work takes further eggs, not other drops.
        let eggs_only = self.rt.laid_items.contains(&handle) && self.effective_priority(&self.colonists[i], super::Work::Haul).is_none();
        candidates.retain(|l| {
            let at = block_of(l.pos);
            l.handle != handle
                && l.count > 0
                && l.pos.iter().all(|v| v.is_finite())
                && manhattan(at, start) <= SAME_TRIP
                && !claimed.contains(&l.handle)
                && !self.rt.backoff.contains_key(&JobKey::Collect { handle: l.handle })
                && !super::part_spoil::is_loose_part(&l.item)
                && !self.restricted(at)
                && !self.hive_hides(at)
                && (!eggs_only || self.rt.laid_items.contains(&l.handle))
        });
        candidates.sort_by_key(|l| (manhattan(block_of(l.pos), start), l.handle));
        let mut stand = start;
        let mut at_end = first + 1;
        for l in candidates {
            if wanted == 0 || load.is_full() {
                break;
            }
            let stack = w.max_stack(&l.item);
            if l.count > load.room(stack) {
                continue;
            }
            let store = match put {
                Some(_) => Some(dest),
                None => self.deposit_dest(&l.item, self.center, &[]),
            };
            let Some(store) = store else { continue };
            let read = |p| super::escape::base(w, p);
            let next = if super::pathing::pickup_still_in_range(&read, stand, l.pos) {
                stand
            } else if self.rt.rules.task_queue {
                let Some(spot) = self.spare_pickup(i, w, l.handle, block_of(l.pos), store) else { continue };
                spot
            } else {
                block_of(l.pos)
            };
            load.take_whole(l.count, stack);
            wanted = wanted.saturating_sub(l.count);
            stand = next;
            stages.insert(at_end, Stage::new(stand, Action::PickUp { handle: l.handle }));
            at_end += 1;
            match put {
                Some(put) => {
                    let moved = put + (at_end - first - 1);
                    if let Action::Put { count, .. } = &mut stages[moved].action {
                        *count += l.count;
                    }
                }
                None => extra.push(JobKey::Collect { handle: l.handle }),
            }
        }
    }

    /// Pickups already promised: a hauler's collect job or any colonist's queued pickup stage.
    pub(crate) fn claimed_pickups(&self) -> std::collections::HashSet<u64> {
        self.rt
            .claims
            .keys()
            .filter_map(|k| match k {
                JobKey::Collect { handle } => Some(*handle),
                _ => None,
            })
            .chain(
                self.colonists
                    .iter()
                    .filter_map(|c| c.task.as_ref())
                    .flat_map(|t| t.stages.iter())
                    .filter_map(|s| match &s.action {
                        Action::PickUp { handle } => Some(*handle),
                        _ => None,
                    }),
            )
            .collect()
    }

    /// Runs `f` on the pickable stacks lying on stockpile zones; one scan per game tick, shared by planning and staging.
    pub(crate) fn with_ground<R>(&self, w: &dyn World, f: impl FnOnce(&[Loose]) -> R) -> R {
        let now = w.time();
        let mut cache = self.rt.ground_cache.borrow_mut();
        if cache.as_ref().is_none_or(|(at, _)| *at != now) {
            *cache = Some((now, self.scan_ground(w)));
        }
        let claimed = self.claimed_pickups();
        let stacks: Vec<Loose> = cache
            .as_ref()
            .map(|(_, v)| {
                v.iter()
                    .filter(|l| !claimed.contains(&l.handle))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        f(&stacks)
    }

    fn scan_ground(&self, w: &dyn World) -> Vec<Loose> {
        let mut out: Vec<Loose> = Vec::new();
        for z in self
            .zones
            .iter()
            .filter(|z| z.kind == ZoneKind::Stockpile)
            .take(MAX_ZONES)
        {
            let centre = [
                (z.min[0] + z.max[0]) / 2,
                (z.min[1] + z.max[1]) / 2,
                (z.min[2] + z.max[2]) / 2,
            ];
            let reach = (0..3)
                .map(|i| (z.max[i] - z.min[i]) / 2 + 1)
                .max()
                .unwrap_or(1)
                .min(MAX_RADIUS);
            for l in w.items(centre, reach) {
                if out.len() >= MAX_STACKS {
                    return out;
                }
                let fits =
                    l.count > 0 && l.pos.iter().all(|v| v.is_finite()) && z.contains_point(l.pos);
                if fits
                    && !super::part_spoil::is_loose_part(&l.item)
                    && !out.iter().any(|o| o.handle == l.handle)
                    && w.ground_pickable(l.handle)
                {
                    out.push(l);
                }
            }
        }
        out
    }

    /// How many of `item` lie unclaimed and pickable on stockpile cells.
    pub(crate) fn ground_available(&self, w: &dyn World, item: &str) -> u32 {
        self.with_ground(w, |g| {
            g.iter()
                .filter(|l| l.item == item)
                .fold(0u32, |n, l| n.saturating_add(l.count))
        })
    }

    /// The nearest pickable stack of `item` on a stockpile cell with at most `max` in it (a pickup takes the whole stack).
    pub(crate) fn ground_source(
        &self,
        w: &dyn World,
        item: &str,
        near: super::Pos,
        max: u32,
    ) -> Option<Loose> {
        self.with_ground(w, |g| {
            g.iter()
                .filter(|l| l.item == item && l.count <= max && !self.hides(block_of(l.pos), item))
                .min_by_key(|l| manhattan(block_of(l.pos), near))
                .cloned()
        })
    }
}
