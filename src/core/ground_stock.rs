//! Items lying on a stockpile zone count as stock for build orders and can be fetched from there.

use super::camp::{block_of, Camp, ZoneKind};
use super::jobs::{Action, JobKey};
use super::{manhattan, Loose, World};

/// Stockpile zones and loose stacks looked at per scan, so a huge zone can't cost a tick.
const MAX_ZONES: usize = 8;
const MAX_RADIUS: i32 = 24;
const MAX_STACKS: usize = 256;

impl Camp {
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
                .filter(|l| l.item == item && l.count <= max)
                .min_by_key(|l| manhattan(block_of(l.pos), near))
                .cloned()
        })
    }
}
