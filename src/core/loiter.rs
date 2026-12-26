//! Idle colonists leave building sites, pits, doorways and one-wide paths (#671): nothing steers a colonist
//! without a task, so it stays where its last job left it and the villager brain strolls it about from there.

use super::camp::{Camp, Task, TaskKind, block_of, standable};
use super::jobs::{Action, Stage};
use super::{BlockView, Pos, World, dist2, manhattan};

/// How long a colonist stays at its resting spot before the next pass looks at it again; open work ends the
/// rest sooner.
pub(crate) const REST_TICKS: u32 = 300;
/// How far from its anchor (its bed, else the hall) a resting spot is looked for.
const RADIUS: i32 = 6;
/// Squared distance two idle colonists keep between their resting spots.
const APART2: f64 = 2.0 * 2.0;

fn solid(w: &dyn World, p: Pos) -> bool {
    !matches!(w.block(p), BlockView::Air | BlockView::Unloaded)
}

/// A wall beside the cell, at feet or head height.
fn walled(w: &dyn World, p: Pos, dx: i32, dz: i32) -> bool {
    solid(w, [p[0] + dx, p[1], p[2] + dz]) || solid(w, [p[0] + dx, p[1] + 1, p[2] + dz])
}

/// A doorway or one-wide path (walls on opposite sides) or a hole (walls on three sides).
pub(crate) fn narrow(w: &dyn World, p: Pos) -> bool {
    let (west, east, north, south) = (walled(w, p, -1, 0), walled(w, p, 1, 0), walled(w, p, 0, -1), walled(w, p, 0, 1));
    (west && east) || (north && south) || [west, east, north, south].into_iter().filter(|b| *b).count() >= 3
}

impl Camp {
    /// Whether `p` lies on an unfinished order's site, with a block of margin.
    pub(crate) fn on_building_site(&self, p: Pos) -> bool {
        self.orders.iter().filter(|o| !o.done).any(|o| {
            let (min, max) = o.bounds();
            (min[0] - 1..=max[0] + 1).contains(&p[0]) && (min[2] - 1..=max[2] + 1).contains(&p[2]) && (min[1] - 4..=max[1]).contains(&p[1])
        })
    }

    /// A resting task for the idle colonist `i` if it stands where nobody should idle, else `None`.
    pub(crate) fn plan_loiter(&self, i: usize, w: &dyn World, now: u64) -> Option<Task> {
        let id = self.colonists[i].id;
        if self.rt.escape.cases.contains_key(&id) {
            return None;
        }
        let here = block_of(w.colonist_pos(id)?);
        if !self.on_building_site(here) && !narrow(w, here) {
            return None;
        }
        // Only one that can walk out: a trapped colonist is the escape logic's.
        let pos = w.colonist_pos(id)?;
        if super::escape::judge(w, pos, &self.escape_goals(i), self.rt.rules.task_queue.then(|| w.traversal(id))) != super::escape::Verdict::Free {
            return None;
        }
        let anchor = self.colonists[i].bed.unwrap_or(self.center);
        let from = w.colonist_pos(id)?;
        let taken: Vec<Pos> = self.colonists.iter().enumerate().filter(|(j, _)| *j != i)
            .flat_map(|(_, c)| {
                let resting = c.task.as_ref().filter(|t| t.kind == TaskKind::Loiter).and_then(|t| t.stages.front()).map(|s| s.at);
                resting.into_iter().chain(w.colonist_pos(c.id).map(block_of))
            })
            .collect();
        let mut best: Option<((u32, i32), Pos)> = None;
        for dy in -1..=1 {
            for dx in -RADIUS..=RADIUS {
                for dz in -RADIUS..=RADIUS {
                    let p = [anchor[0] + dx, anchor[1] + dy, anchor[2] + dz];
                    if !standable(w, p) || self.on_building_site(p) || narrow(w, p) || self.burning_cell(p) || super::infest::forbids(self, &self.colonists[i], p) {
                        continue;
                    }
                    let centre = [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5];
                    if taken.iter().any(|t| dist2(centre, *t) < APART2) {
                        continue;
                    }
                    let score = (manhattan(p, anchor), dist2(from, p) as i32);
                    if best.is_none_or(|(s, _)| score < s) {
                        best = Some((score, p));
                    }
                }
            }
        }
        let (_, spot) = best?;
        let task = Task::new(TaskKind::Loiter, vec![Stage { at: spot, action: Action::Watch, dwell: REST_TICKS, colony_chest: false, optional: false }], vec![], now);
        (!super::infest::barred(self, &self.colonists[i], &task.stages)).then_some(task)
    }
}
