//! #680: counts how colonists behave over a long play test (`/foundry debug ai`).
//!
//! Off until an operator turns it on: `Camp::ai` is `None` and every hook is one check of it.
//! It only reads the camp and the world. The counts are saved with the camp, so a long test may be
//! played in parts.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::camp::{
    BACKOFF_TICKS, Camp, HUNGRY, STARVING, TaskKind, block_of, in_cell, still_open, supports_worker,
    within_build_range,
};
use super::jobs::{Action, Detail, JobKey, REACH2};
use super::{ColonistId, Line, Vec3, Work, World, dist2};
use crate::line;

/// Longer than this hungry with food in reach breaks the limit (30 s).
pub const HUNGRY_LIMIT: u64 = 600;
/// Longer than this tired at night with a free bed breaks the limit (1 min).
pub const TIRED_LIMIT: u64 = 1200;
/// Walking without getting a block further for this long counts as stuck (20 s).
pub const STUCK_LIMIT: u64 = 400;
/// A walk taken up again this soon after it was dropped is the same walk: a failed one is retried.
const SAME_WALK: u64 = BACKOFF_TICKS + 100;
/// Standing at its spot longer than this without being able to work also counts as stuck (2 s).
pub const STILL_LIMIT: u64 = 40;
/// The longest pause between two blocks in reach may not pass this.
pub const PAUSE_LIMIT: u64 = 5;
/// Idle with open work may not reach this share of the working day, in percent.
pub const IDLE_LIMIT_PERCENT: u64 = 5;
/// Idle with open work this long at a stretch is noted with what was open (10 s).
pub const IDLE_NOTE: u64 = 200;
/// How many of the longest held up jobs the table names.
const HELD_LINES: usize = 8;
/// How many breaches are kept with what the colonist was doing.
const NOTE_CAP: usize = 300;

/// One colonist's counts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Counts {
    /// Ticks of the working day it was watched, and those it stood idle with work it could take.
    pub work_ticks: u64,
    pub idle_ticks: u64,
    /// Those it stood idle while all work of its trades was held up: missing material, a failed try, full arms.
    pub held_up_ticks: u64,
    pub no_paths: u32,
    /// Times the camp moved it because it could not walk out by itself.
    pub rescues: u32,
    /// Times it walked for more than [`STUCK_LIMIT`] without getting anywhere.
    pub stuck: u32,
    /// Pauses between two blocks in reach: how many were measured, their sum and the longest.
    pub pauses: u64,
    pub pause_ticks: u64,
    pub pause_max: u64,
    pub hungry_ticks: u64,
    pub hungry_longest: u64,
    pub tired_ticks: u64,
    pub tired_longest: u64,
    /// Fights given up because no way led to the target.
    pub lost_fights: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Watch {
    counts: Counts,
    idle_run: u64,
    hungry_run: u64,
    tired_run: u64,
    walk: Option<Walk>,
    /// A block was finished at this tick; the ticks without work on the next one so far.
    pause: Option<(u64, u64)>,
    /// What those ticks of the pause went on, by [`Wait`].
    pause_why: [u64; 3],
    /// Where it has stood unable to work, since when.
    still: Option<Walk>,
}

/// Why a block in reach is not being worked on yet.
#[derive(Clone, Copy, Debug)]
enum Wait {
    /// The colonist has no task: the next block is not given out yet.
    Task,
    /// Its body or footing is in the way of the block.
    InWay,
    /// Anything else, such as a walk out from under the building site.
    Other,
}

/// A walk that has not got anywhere yet: from where, since when, last seen and whether it was counted.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Walk {
    from: Vec3,
    since: u64,
    seen: u64,
    counted: bool,
}

/// The counters while they are on.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AiCounters {
    /// Ticks sampled since they were turned on.
    pub ticks: u64,
    watch: BTreeMap<ColonistId, Watch>,
    /// Ticks colonists stood by held up work, by the job and what kept them from it.
    held: BTreeMap<String, u64>,
    /// The first breaches, each with what the colonist was doing then.
    notes: Vec<String>,
    /// Turned on since the server started; `false` for counters that came back with the save.
    #[serde(skip)]
    live: bool,
}

impl AiCounters {
    fn entry(&mut self, id: ColonistId) -> &mut Watch {
        self.watch.entry(id).or_default()
    }

    /// The counts of colonist `id` (zero when it was never seen).
    pub fn counts(&self, id: ColonistId) -> Counts {
        self.watch
            .get(&id)
            .map(|w| w.counts.clone())
            .unwrap_or_default()
    }

    pub(crate) fn no_path(&mut self, id: ColonistId) {
        self.entry(id).counts.no_paths += 1;
    }

    pub(crate) fn rescue(&mut self, id: ColonistId) {
        self.entry(id).counts.rescues += 1;
    }

    pub(crate) fn lost_fight(&mut self, id: ColonistId) {
        self.entry(id).counts.lost_fights += 1;
    }

    pub(crate) fn block_done(&mut self, id: ColonistId, now: u64) {
        let watch = self.entry(id);
        if let Some((_, waited)) = watch.pause.replace((now, 0)) {
            watch.measured(waited);
        }
        watch.pause_why = [0; 3];
    }
}

impl Watch {
    fn measured(&mut self, waited: u64) {
        self.counts.pauses += 1;
        self.counts.pause_ticks += waited;
        self.counts.pause_max = self.counts.pause_max.max(waited);
    }
}

/// What the camp shows of one colonist this tick.
struct Seen {
    at: Vec3,
    /// `None`: not a time it works; else whether it stands idle with work open to it, or what held up work it
    /// stands by.
    idle: Option<(bool, Option<String>)>,
    hungry: bool,
    tired: bool,
    walking: bool,
    /// It stands where its task wants it.
    arrived: bool,
    /// At its spot and unable to work: in its own way, or short of its item.
    unable: bool,
    /// The block it works or waits by: (in reach, work has started, why not). `None` when it walks or does
    /// something else.
    block: Option<(bool, bool, Wait)>,
}

impl Camp {
    /// Turns the counters on, from zero, or off.
    pub fn set_ai_counters(&mut self, on: bool) {
        self.ai = on.then(|| Box::new(AiCounters { live: true, ..AiCounters::default() }));
    }

    /// A job given up because its colonist stood stuck on it counts as stuck, short of the limit or not.
    pub(crate) fn count_stall(&mut self, i: usize, w: &dyn World, now: u64) {
        let Some(mut ai) = self.ai.take() else {
            return;
        };
        let watch = ai.entry(self.colonists[i].id);
        if !watch.still.is_some_and(|s| s.counted) {
            watch.counts.stuck += 1;
            if ai.notes.len() < NOTE_CAP {
                ai.notes.push(self.ai_note(i, w, now, "stood still and gave up its job"));
            }
        }
        self.ai = Some(ai);
    }

    /// Reads every colonist once; called at the end of a tick.
    pub(crate) fn sample_ai(&mut self, w: &dyn World, now: u64) {
        let Some(mut ai) = self.ai.take() else {
            return;
        };
        ai.ticks += 1;
        let acting = self.rt.acting;
        for i in 0..self.colonists.len() {
            let id = self.colonists[i].id;
            self.rt.acting = Some(id);
            let Some(seen) = self.observe(i, w, now) else {
                let watch = ai.entry(id);
                (watch.idle_run, watch.hungry_run, watch.tired_run) = (0, 0, 0);
                (watch.walk, watch.pause, watch.still) = (None, None, None);
                continue;
            };
            let watch = ai.entry(id);
            let mut broke = Vec::new();
            if let Some((idle, held_up)) = &seen.idle {
                watch.counts.work_ticks += 1;
                watch.counts.idle_ticks += u64::from(*idle);
                watch.counts.held_up_ticks += u64::from(held_up.is_some());
            }
            if let Some((_, Some(what))) = &seen.idle {
                if ai.held.len() < NOTE_CAP || ai.held.contains_key(what) {
                    *ai.held.entry(what.clone()).or_default() += 1;
                }
            }
            let watch = ai.entry(id);
            watch.idle_run = match seen.idle {
                Some((true, _)) => watch.idle_run + 1,
                _ => 0,
            };
            if watch.idle_run == IDLE_NOTE {
                broke.push(format!("idle {IDLE_NOTE} ticks with open work"));
            }
            watch.hungry_run = if seen.hungry { watch.hungry_run + 1 } else { 0 };
            watch.counts.hungry_ticks += u64::from(seen.hungry);
            watch.counts.hungry_longest = watch.counts.hungry_longest.max(watch.hungry_run);
            watch.tired_run = if seen.tired { watch.tired_run + 1 } else { 0 };
            watch.counts.tired_ticks += u64::from(seen.tired);
            watch.counts.tired_longest = watch.counts.tired_longest.max(watch.tired_run);
            if watch.hungry_run == HUNGRY_LIMIT + 1 {
                let food = self.food_source(i, w, now);
                broke.push(format!("hungry {} ticks, food {food:?}", watch.hungry_run));
            }
            if watch.tired_run == TIRED_LIMIT + 1 {
                let bed = self.colonists[i].bed;
                broke.push(format!("tired {} ticks, bed {bed:?}", watch.tired_run));
            }
            if seen.arrived {
                watch.walk = None;
            } else if seen.walking {
                let near =
                    |from: Vec3| (0..3).map(|k| (seen.at[k] - from[k]).powi(2)).sum::<f64>() < 1.0;
                let mut walk = match watch.walk {
                    Some(walk) if near(walk.from) && now.saturating_sub(walk.seen) <= SAME_WALK => {
                        walk
                    }
                    _ => Walk {
                        from: seen.at,
                        since: now,
                        seen: now,
                        counted: false,
                    },
                };
                walk.seen = now;
                if !walk.counted && now.saturating_sub(walk.since) > STUCK_LIMIT {
                    watch.counts.stuck += 1;
                    walk.counted = true;
                    broke.push(format!("stuck since t={}", walk.since));
                }
                watch.walk = Some(walk);
            }
            if seen.unable {
                let stayed = |from: Vec3| (0..3).map(|k| (seen.at[k] - from[k]).powi(2)).sum::<f64>() < 0.01;
                let mut still = match watch.still {
                    Some(still) if stayed(still.from) => still,
                    _ => Walk { from: seen.at, since: now, seen: now, counted: false },
                };
                still.seen = now;
                if !still.counted && now.saturating_sub(still.since) > STILL_LIMIT {
                    watch.counts.stuck += 1;
                    still.counted = true;
                    broke.push(format!("stuck at its spot since t={}", still.since));
                }
                watch.still = Some(still);
            } else {
                watch.still = None;
            }
            // Standing in its own way is a pause too, block finished before it or not.
            if matches!(seen.block, Some((true, false, Wait::InWay))) && watch.pause.is_none() {
                watch.pause = Some((now.saturating_sub(1), 0));
                watch.pause_why = [0; 3];
            }
            if let Some((done_at, waited)) = watch.pause {
                // The tick the block was finished is no pause.
                if done_at < now {
                    match seen.block {
                        Some((true, true, _)) => {
                            if waited > PAUSE_LIMIT {
                                let [task, in_way, other] = watch.pause_why;
                                broke.push(format!("paused {waited} ticks between blocks (no task {task}, in the way {in_way}, other {other})"));
                            }
                            watch.measured(waited);
                            watch.pause = None;
                        }
                        Some((true, false, why)) => {
                            watch.pause_why[why as usize] += 1;
                            watch.pause = Some((done_at, waited + 1));
                        }
                        // A walk or another errand is no pause, unless it first stood in its own way.
                        Some((false, ..)) | None => {
                            let in_way = watch.pause_why[Wait::InWay as usize];
                            if in_way > PAUSE_LIMIT {
                                broke.push(format!("stood {in_way} ticks in its own way, then left the block"));
                                watch.measured(waited);
                            }
                            watch.pause = None;
                        }
                    }
                }
            }
            for what in broke {
                if ai.notes.len() < NOTE_CAP {
                    ai.notes.push(self.ai_note(i, w, now, &what));
                }
            }
        }
        self.rt.acting = acting;
        self.ai = Some(ai);
    }

    /// What colonist `i` was doing when it broke a limit.
    fn ai_note(&self, i: usize, w: &dyn World, now: u64, what: &str) -> String {
        let c = &self.colonists[i];
        let at = w.colonist_pos(c.id).map(block_of);
        let task = c.task.as_ref();
        let task = task.map(|t| (&t.kind, t.stages.front().map(|s| (&s.action, s.at))));
        let open = self.choose(i, w).map(|j| (j.key, j.at));
        let note = format!(
            "t={now} {} {what}: at {at:?} task {task:?} open {open:?} status {}",
            c.name, c.status
        );
        note.chars().take(400).collect()
    }

    /// The breaches of `/foundry debug ai breaches`.
    pub fn ai_breaches(&self) -> Vec<Line> {
        let notes = self.ai.iter().flat_map(|ai| ai.notes.iter());
        notes.map(|n| Line::lit(n.clone())).collect()
    }

    fn observe(&self, i: usize, w: &dyn World, now: u64) -> Option<Seen> {
        let c = &self.colonists[i];
        let at = w.colonist_pos(c.id)?;
        if c.prisoner.is_some() || self.rt.downed.contains(&c.id) {
            return None;
        }
        let task = c.task.as_ref();
        let stage = task.and_then(|t| t.stages.front());
        let bedtime = self.bedtime(i, w);
        let free = !c.drafted && c.mind.active.is_none() && !self.off_board(i);
        let resting = task.is_none_or(|t| t.kind == TaskKind::Loiter);
        let idle = (free && !bedtime && !self.off_hours(i, w) && !c.asleep && !c.sick && !c.is_child(now))
            .then(|| {
                let open = resting && self.open_work(i, w);
                (open, (resting && !open).then(|| self.held_up_work(i, w)).flatten())
            });
        let hungry = c.hunger < if c.asleep { STARVING } else { HUNGRY }
            && self.food_source(i, w, now).is_some();
        let on_watch = c.hired == Some(Work::Guard) && !self.rt.threats.is_empty();
        let tired = bedtime && !c.asleep && free && !on_watch && self.has_free_bed(i);
        let walking = !c.asleep && stage.is_some_and(|s| dist2(at, s.at) > REACH2);
        let arrived = c.asleep || stage.is_some_and(|s| dist2(at, s.at) <= REACH2);
        let near_spot = |s: &crate::core::jobs::Stage| dist2(at, s.at) <= REACH2 && task.is_some_and(|t| t.worked == 0 && t.dug == 0.0);
        let unable = !c.asleep && stage.filter(|s| near_spot(s)).is_some_and(|s| match &s.action {
            Action::Place { pos, .. } | Action::SwapBlock { pos, .. } => within_build_range(at, *pos) && in_cell(at, *pos),
            Action::Break { pos, .. } => task.is_some_and(|t| matches!(t.kind, TaskKind::Job(JobKey::Clear { .. }))) && within_build_range(at, *pos) && supports_worker(w, at, *pos),
            Action::PickUp { handle } => block_of(at) == s.at && w.loose_position(*handle, s.at).is_some_and(|p| (0..3).map(|k| (p[k] - at[k]).powi(2)).sum::<f64>() > 9.0),
            _ => false,
        });
        let block = match task {
            None => self
                .block_waiting_in_reach(i, at, w)
                .then_some((true, false, Wait::Task)),
            Some(t) if matches!(&t.kind, TaskKind::Job(key) if super::task_queue::queueable(key)) => {
                match stage.map(|s| &s.action) {
                    Some(action @ (
                        Action::Place { pos, .. }
                        | Action::SwapBlock { pos, .. }
                        | Action::Break { pos, .. }
                        | Action::Turn { pos }
                    )) => {
                        let in_way = match action {
                            Action::Place { .. } | Action::SwapBlock { .. } => in_cell(at, *pos),
                            Action::Break { .. } => supports_worker(w, at, *pos),
                            _ => false,
                        };
                        let why = if in_way { Wait::InWay } else { Wait::Other };
                        Some((within_build_range(at, *pos), t.worked > 0 || t.dug > 0.0, why))
                    }
                    _ => None,
                }
            }
            Some(_) => None,
        };
        Some(Seen {
            at: [at[0], block_of(at)[1] as f64, at[2]],
            idle,
            hungry,
            tired,
            walking,
            arrived,
            unable,
            block,
        })
    }

    /// Whether the board holds a job colonist `i` may take now. The dispatcher decides, so work that waits for
    /// material, another trade or a free hand is not open to it.
    fn open_work(&self, i: usize, w: &dyn World) -> bool {
        self.choose(i, w).is_some_and(|j| still_open(&j, w))
    }

    /// The first free job of colonist `i`'s trades on the board, whatever keeps the colonist from it, with
    /// what does.
    fn held_up_work(&self, i: usize, w: &dyn World) -> Option<String> {
        let c = &self.colonists[i];
        let j = self.rt.board.iter().find(|j| {
            !self.rt.claims.contains_key(&j.key)
                && self.permitted(c, j)
                && self.job_priority(c, &j.key).is_some()
                && still_open(j, w)
        })?;
        let key = format!("{:?}", j.key);
        let kind = key.split([' ', '(']).next().unwrap_or_default();
        let why = if let Some((_, reason)) = self.rt.backoff.get(&j.key) {
            format!("waits after a failed try ({reason:?})")
        } else if self.rt.reach.blocks(c.id, j.at) {
            "no way to it".into()
        } else if self.retry_later(c.id, &j.key) {
            "tried again later".into()
        } else if self.clear_occupied_elsewhere(i, w, j) {
            "someone stands there".into()
        } else if let Detail::Place { item, .. } = &j.detail && self.awaiting_material(c.id, &j.key, item) {
            format!("waits for {item}")
        } else if !w.cargo_overflow(c.id).is_empty() {
            "its hands are full".into()
        } else {
            "not offered".into()
        };
        Some(format!("{kind} at {:?}: {why}", j.at))
    }

    /// Whether a block job it could take, or holds, lies in reach while it has no task.
    fn block_waiting_in_reach(&self, i: usize, at: Vec3, w: &dyn World) -> bool {
        let c = &self.colonists[i];
        self.rt.board.iter().any(|j| {
            super::task_queue::queueable(&j.key)
                && within_build_range(at, j.at)
                && self.rt.claims.get(&j.key).is_none_or(|by| *by == c.id)
                && !self.rt.backoff.contains_key(&j.key)
                && self.job_priority(c, &j.key).is_some()
                && still_open(j, w)
        })
    }

    fn has_free_bed(&self, i: usize) -> bool {
        if self.colonists[i]
            .bed
            .is_some_and(|b| self.rt.beds.contains(&b))
        {
            return true;
        }
        let hospital = self.hospital_beds();
        self.rt
            .home_beds
            .iter()
            .any(|b| !hospital.contains(b) && self.colonists.iter().all(|c| c.bed != Some(*b)))
    }

    /// The table of `/foundry debug ai`: a header, one row per colonist, the whole camp and the limits
    /// broken. Times are ticks.
    pub fn ai_report(&self) -> Vec<Line> {
        let Some(ai) = self.ai.as_deref() else {
            return vec![line!(
                "message.foundry_settlements.ai_off",
                "AI counters are off. Turn them on with /foundry debug ai on."
            )];
        };
        let mut out = vec![
            line!(
                "message.foundry_settlements.ai_header",
                "AI counters of %s after %s ticks:",
                self.name.clone(),
                ai.ticks
            ),
            line!(
                "message.foundry_settlements.ai_columns",
                "name | idle % | held up % | no path | rescues | stuck | pause avg/max | hungry total/longest | tired total/longest | lost fights"
            ),
        ];
        if !ai.live {
            out.insert(1, Line::lit("Still counting since before the restart; /foundry debug ai off stops it."));
        }
        let mut total = Counts::default();
        for c in &self.colonists {
            out.push(row(Line::lit(c.name.clone()), &ai.counts(c.id)));
        }
        // The camp's row keeps those who died or left while counted.
        for n in ai.watch.values().map(|w| &w.counts) {
            total.work_ticks += n.work_ticks;
            total.idle_ticks += n.idle_ticks;
            total.held_up_ticks += n.held_up_ticks;
            total.no_paths += n.no_paths;
            total.rescues += n.rescues;
            total.stuck += n.stuck;
            total.pauses += n.pauses;
            total.pause_ticks += n.pause_ticks;
            total.pause_max = total.pause_max.max(n.pause_max);
            total.hungry_ticks += n.hungry_ticks;
            total.hungry_longest = total.hungry_longest.max(n.hungry_longest);
            total.tired_ticks += n.tired_ticks;
            total.tired_longest = total.tired_longest.max(n.tired_longest);
            total.lost_fights += n.lost_fights;
        }
        out.push(row(
            line!("message.foundry_settlements.ai_all", "All"),
            &total,
        ));
        let mut held: Vec<(&String, &u64)> = ai.held.iter().collect();
        held.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        out.extend(held.into_iter().take(HELD_LINES).map(|(what, ticks)| Line::lit(format!("held up {ticks} ticks by {what}"))));
        // Nothing sampled yet: no verdict.
        if ai.ticks == 0 {
            return out;
        }
        let mut broken = Vec::new();
        if total.hungry_longest > HUNGRY_LIMIT {
            broken.push(line!(
                "message.foundry_settlements.ai_limit_hungry",
                "hungry too long"
            ));
        }
        if total.tired_longest > TIRED_LIMIT {
            broken.push(line!(
                "message.foundry_settlements.ai_limit_tired",
                "too late to bed"
            ));
        }
        if total.stuck > 0 {
            broken.push(line!("message.foundry_settlements.ai_limit_stuck", "stuck"));
        }
        if total.pause_max > PAUSE_LIMIT || total.pause_ticks * 2 >= total.pauses.max(1) {
            broken.push(line!(
                "message.foundry_settlements.ai_limit_pause",
                "pauses between blocks"
            ));
        }
        if total.idle_ticks * 100 >= total.work_ticks.max(1) * IDLE_LIMIT_PERCENT {
            broken.push(line!(
                "message.foundry_settlements.ai_limit_idle",
                "idle with open work"
            ));
        }
        out.push(if broken.is_empty() {
            line!(
                "message.foundry_settlements.ai_limits_met",
                "All limits are met."
            )
        } else {
            line!(
                "message.foundry_settlements.ai_limits_broken",
                "Limits broken: %s",
                Line::joined(broken, ", ")
            )
        });
        out
    }
}

/// `value / per` with one decimal.
fn tenths(value: u64, per: u64) -> String {
    let t = if per == 0 {
        0
    } else {
        (value * 10 + per / 2) / per
    };
    format!("{}.{}", t / 10, t % 10)
}

fn row(name: Line, n: &Counts) -> Line {
    line!(
        "message.foundry_settlements.ai_row",
        "%s | %s | %s | %s | %s | %s | %s/%s | %s/%s | %s/%s | %s",
        name,
        tenths(n.idle_ticks * 100, n.work_ticks),
        tenths(n.held_up_ticks * 100, n.work_ticks),
        n.no_paths,
        n.rescues,
        n.stuck,
        tenths(n.pause_ticks, n.pauses),
        n.pause_max,
        n.hungry_ticks,
        n.hungry_longest,
        n.tired_ticks,
        n.tired_longest,
        n.lost_fights
    )
}
