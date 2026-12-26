//! I5: clearing job, guard party coordination, civilian keep-out and reward (specs/INFESTATION.md 6).

use super::{DEFEATED_INFESTATION, HIVE_BLOCK, INSECTS, KEEP_OUT_RADIUS, Open, Settings, Site, SiteKind, drop_site_at, is_infested_block};
use crate::core::camp::{BACKOFF_TICKS, Camp, Colonist, Task, TaskKind, block_of, job_tool, melee_rank};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{BlockView, ColonistId, Counts, Line, Pos, Reason, Slot, Vec3, Work, World, Creature, areas, dig_time, hand_use, ores, ranged};
use crate::line;

/// A guard below this health falls back and stays off the job.
pub const RETREAT_HEALTH: f32 = 0.35;
pub const SMASH_TICKS: u32 = 200;
pub const GUARD_XP: u32 = 6;
const GATHER_REACH: f64 = 12.0;
const GATHER_AT: f64 = 10.0;
const FIGHT_REACH: f64 = 10.0;
const WAIT_TICKS: u32 = 6_000;

pub fn slots_needed(kind: SiteKind) -> usize {
    match kind {
        SiteKind::Hive | SiteKind::Spawner => 2,
        SiteKind::Nest => 1,
    }
}

pub fn auto_clear(kind: SiteKind, rules: &Settings) -> bool {
    kind == SiteKind::Hive && rules.auto_clear
}

pub(crate) fn wanted(site: &Site, rules: &Settings) -> bool {
    site.clear || (!site.left && auto_clear(site.kind, rules))
}

pub(crate) fn plan(camp: &Camp, _w: &dyn World, board: &mut Vec<Job>) {
    for s in camp.infest_sites.iter().filter(|s| wanted(s, &camp.rt.infest_rules)) {
        for slot in 0..slots_needed(s.kind) as u8 {
            let key = JobKey::ClearSite { site: s.id, slot };
            board.push(Job { key, at: s.pos, urgent: true, detail: Detail::ClearSite { site: s.id, slot } });
        }
    }
}

fn distance(a: Vec3, p: Pos) -> f64 {
    (0..3).map(|k| (a[k] - f64::from(p[k]) - 0.5).powi(2)).sum::<f64>().sqrt()
}

fn armed(camp: &Camp, i: usize, w: &dyn World) -> bool {
    let id = camp.colonists[i].id;
    let hands = hand_use::check_equip(&camp.colonists[i].body, Slot::MainHand, Some("weapon"), hand_use::threshold(&camp.rt.rules));
    hands.is_ok()
        && (w.equipment(id).get(&Slot::MainHand).is_some_and(|h| melee_rank(w, h).is_some())
            || w.cargo(id).keys().any(|k| melee_rank(w, k).is_some())
            || ranged::weapon(w, id).is_some())
}

/// Where guard `i` waits for its partner: where it stands if near enough, else a spot towards it.
fn gather_cell(camp: &Camp, i: usize, w: &dyn World, site: Pos) -> Result<Pos, Reason> {
    let at = w.colonist_pos(camp.colonists[i].id).ok_or(Reason::Unloaded)?;
    let d = distance(at, site);
    if d <= GATHER_REACH {
        return Ok(block_of(at));
    }
    let near: Vec3 = std::array::from_fn(|k| f64::from(site[k]) + (at[k] - f64::from(site[k])) * GATHER_AT / d);
    let near = block_of(near);
    Ok(camp.stand_spot(w, near, near, i))
}

fn wait_stage(camp: &Camp, i: usize, w: &dyn World, site: Pos) -> Result<Stage, Reason> {
    Ok(Stage::timed(gather_cell(camp, i, w, site)?, Action::Watch, WAIT_TICKS))
}

/// Fight what is around the site, then smash it (every cell of a nest).
fn advance_stages(camp: &Camp, i: usize, w: &dyn World, site: &Site) -> Vec<Stage> {
    let fights = camp.rt.threats.iter().filter(|t| distance(t.pos, site.pos) <= FIGHT_REACH);
    let mut stages: Vec<Stage> = fights.map(|t| Stage::new(block_of(t.pos), Action::Attack { target: t.handle })).collect();
    let cells = if site.cells.is_empty() { vec![site.pos] } else { site.cells.clone() };
    for pos in cells {
        stages.push(Stage::timed(camp.stand_spot(w, pos, pos, i), Action::Smash { pos }, SMASH_TICKS));
    }
    stages
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(
    camp: &mut Camp,
    i: usize,
    job: &Job,
    w: &dyn World,
    _cargo: &Counts,
    stages: &mut Vec<Stage>,
    _reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    let JobKey::ClearSite { site, slot } = job.key else { return Err(Reason::Refused("unknown job".into())) };
    let k = camp.infest_sites.iter().position(|s| s.id == site).ok_or(Reason::Refused("no hive site".into()))?;
    if !wanted(&camp.infest_sites[k], &camp.rt.infest_rules) {
        return Err(Reason::Refused("hive site left alone".into()));
    }
    if !armed(camp, i, w) {
        return Err(Reason::GuardsNoWeapons);
    }
    let id = camp.colonists[i].id;
    let party = &mut camp.infest_sites[k].party;
    for p in party.iter_mut().filter(|p| **p == Some(id)) {
        *p = None;
    }
    *party.get_mut(usize::from(slot)).ok_or(Reason::Refused("no such place".into()))? = Some(id);
    if camp.infest_sites[k].gathered {
        stages.extend(advance_stages(camp, i, w, &camp.infest_sites[k]));
    } else {
        stages.push(wait_stage(camp, i, w, camp.infest_sites[k].pos)?);
    }
    Ok(())
}

pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, _now: u64) -> Result<bool, Reason> {
    let Action::Smash { pos } = *action else { return Err(Reason::Refused("unknown job".into())) };
    let Some(TaskKind::Job(JobKey::ClearSite { site, .. })) = camp.colonists[i].task.as_ref().map(|t| &t.kind) else {
        return Ok(true);
    };
    let Some(kind) = camp.infest_sites.iter().find(|s| s.id == *site).map(|s| s.kind) else { return Ok(true) };
    let view = w.block(pos);
    if view == BlockView::Unloaded {
        return Err(Reason::Unloaded);
    }
    let there = view.id().is_some_and(|id| match kind {
        SiteKind::Hive => id == HIVE_BLOCK,
        SiteKind::Spawner => matches!(id, "minecraft:spawner" | "minecraft:trial_spawner"),
        SiteKind::Nest => is_infested_block(id),
    });
    if there {
        w.break_with(camp.colonists[i].id, pos, None)?;
    }
    // A broken hive is left to the adapter, which also wakes its last defenders.
    if kind != SiteKind::Hive {
        drop_site_at(camp, pos);
    }
    Ok(true)
}

pub(crate) fn permitted(camp: &Camp, c: &Colonist, job: &Job) -> bool {
    let JobKey::ClearSite { site, slot } = job.key else { return false };
    c.hired == Some(Work::Guard)
        && c.body.health_fraction() >= RETREAT_HEALTH
        && camp.infest_sites.iter().any(|s| s.id == site && usize::from(slot) < slots_needed(s.kind))
}

/// Whether `id` still holds place `slot` at `site`: death, hunger, sleep or other work give it up.
fn holds(camp: &Camp, id: ColonistId, site: u32, slot: usize) -> Option<usize> {
    let i = camp.index(id)?;
    let c = &camp.colonists[i];
    let busy = match c.task.as_ref().map(|t| &t.kind) {
        None | Some(TaskKind::Job(JobKey::Defend { .. })) => false,
        Some(TaskKind::Job(JobKey::ClearSite { site: s, slot: k })) => *s != site || usize::from(*k) != slot,
        Some(_) => true,
    };
    (!busy && c.hired == Some(Work::Guard) && !camp.rt.downed.contains(&id)).then_some(i)
}

fn on_site(camp: &Camp, i: usize, site: u32) -> bool {
    matches!(camp.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(JobKey::ClearSite { site: s, .. })) if *s == site)
}

fn set_stages(camp: &mut Camp, i: usize, stages: Vec<Stage>, now: u64) {
    if let Some(t) = camp.colonists[i].task.as_mut() {
        t.stages = stages.into();
        (t.worked, t.dug, t.since, t.best) = (0, 0.0, now, f64::INFINITY);
        t.dig_rate = None;
    }
}

/// Whether a place these stages still walk to lies in a keep-out `c` may not enter; in-place actions walk nowhere.
pub(crate) fn barred<'a>(camp: &Camp, c: &Colonist, stages: impl IntoIterator<Item = &'a Stage>) -> bool {
    stages.into_iter().filter(|s| walks_to(s)).any(|s| forbids(camp, c, s.at))
}

/// [`barred`] by a hive alone, for what is done wherever it is.
pub(crate) fn hive_barred<'a>(camp: &Camp, c: &Colonist, stages: impl IntoIterator<Item = &'a Stage>) -> bool {
    !c.drafted && stages.into_iter().filter(|s| walks_to(s)).any(|s| hive_keeps_out(camp, c, s.at))
}

fn walks_to(s: &Stage) -> bool {
    !matches!(s.action, Action::Eat { .. } | Action::Equip { .. } | Action::Unequip { .. })
}

/// Whether `c` may not be sent to `at`: a hive or its allowed area keeps it away and no player drafted it.
pub(crate) fn forbids(camp: &Camp, c: &Colonist, at: Pos) -> bool {
    !c.drafted && keeps_out(camp, c, at)
}

/// `reason`, or the keep-out's when what is short lies past one: that bars this colonist, not the job.
pub(crate) fn shortage(camp: &mut Camp, i: usize, job: &Job, reason: Reason, now: u64) -> Reason {
    let hid = std::mem::take(camp.rt.hive_hid.get_mut());
    let lacked = match &reason {
        Reason::WaitingFor(what) | Reason::NoTool(what) => Some(what),
        Reason::NoPath => match &job.detail {
            Detail::Place { item, .. } => Some(item),
            _ => None,
        },
        Reason::NoFood if !hid.is_empty() => return areas::reason(camp, &camp.colonists[i]),
        Reason::NoStorageSpace if camp.rt.stockpiles.iter().any(|p| forbids(camp, &camp.colonists[i], *p)) => return areas::reason(camp, &camp.colonists[i]),
        _ => None,
    };
    let Some(what) = lacked.filter(|what| hid.contains(*what)).cloned() else { return reason };
    camp.rt.hive_lacks.entry(camp.colonists[i].id).or_default().insert(what, now + BACKOFF_TICKS);
    areas::reason(camp, &camp.colonists[i])
}

/// Whether `j` needs something `c` lately found only past a hive or an area that still keeps it away.
pub(crate) fn lacking(camp: &Camp, c: &Colonist, j: &Job, w: &dyn World) -> bool {
    let Some(held) = camp.rt.hive_lacks.get(&c.id) else { return false };
    let hive = !c.guards() && camp.infest_sites.iter().any(|s| s.kind == SiteKind::Hive);
    if c.drafted || !hive && areas::of(camp, c).is_none() {
        return false;
    }
    let cargo = w.cargo(c.id);
    needs(camp, j, w).iter().any(|item| held.contains_key(*item) && !cargo.contains_key(*item))
        || job_tool(&j.detail).is_some_and(|kind| {
            // An ore names its shortage by the tier it needs.
            let tier = match j.detail {
                Detail::Dig { .. } => w.block(j.at).id().and_then(ores::min_tool_tier),
                _ => None,
            };
            let serves = |item: &str| kind.matches(item) && tier.is_none_or(|t| dig_time::tool_tier(item) >= t);
            held.contains_key(tier.map_or(kind.name(), |t| crate::core::camp::tier_tool_name(kind, t)))
                && !cargo.keys().any(|item| serves(item))
                && !w.equipment(c.id).get(&Slot::MainHand).is_some_and(|item| serves(item))
        })
}

/// What staging `j` takes from stock by name.
fn needs<'a>(camp: &'a Camp, j: &'a Job, w: &dyn World) -> Vec<&'a str> {
    let inside = |item: &str| w.container(j.at).is_some_and(|c| c.contains_key(item));
    match &j.detail {
        Detail::Place { item, .. }
        | Detail::Deliver { item, .. }
        | Detail::Cable { item, .. }
        | Detail::Supply { item, .. }
        | Detail::MachineLoad { item, .. }
        | Detail::FillTrough { item, .. }
        | Detail::DropFeed { item, .. }
        | Detail::Furnish { item, .. }
        | Detail::Gather { item, .. }
        | Detail::HiveHarvest { tool: item }
        | Detail::Plant { seed: item }
        | Detail::Replant { sapling: item }
        | Detail::Refuel { fuel: item }
        | Detail::Operate { medicine: item, .. }
        | Detail::FeedAnimal { food: item, .. }
        | Detail::Tame { food: item, .. }
        | Detail::Train { food: item, .. }
        | Detail::Breed { food: item, .. } => vec![item.as_str()],
        Detail::CookLoad { raw: input, fuel } | Detail::SmeltLoad { ore: input, fuel, .. } => {
            let mut all = vec![input.as_str()];
            if !inside(fuel) {
                all.push(fuel.as_str());
            }
            all
        }
        Detail::Decorate { recipe } | Detail::Prepare { recipe, .. } => recipe.inputs.iter().map(|(item, _)| item.as_str()).collect(),
        Detail::Bill { work } => work.recipe.inputs.iter().map(|(item, _)| item.as_str()).collect(),
        Detail::CraftStep { job, step, .. } => camp.craft_jobs.iter().find(|c| c.id == *job).and_then(|c| c.steps.get(*step as usize)).map_or_else(Vec::new, |s| s.inputs.iter().map(|(item, _)| item.as_str()).collect()),
        _ => Vec::new(),
    }
}

/// Gives a freshly planned errand back, with its reservations released, when it leads into a keep-out.
pub(crate) fn hive_free(camp: &mut Camp, i: usize, task: Task) -> Option<Task> {
    if !barred(camp, &camp.colonists[i], &task.stages) {
        return Some(task);
    }
    for (pos, item, n) in &task.reserved {
        camp.unreserve(*pos, item, *n);
    }
    None
}

/// A walk that is no task (a break, a prison round, a carry): a civilian stops short of a keep-out.
pub(crate) fn civil_walk(camp: &Camp, i: usize, w: &mut dyn World, to: Pos, speed: f64) {
    let c = &camp.colonists[i];
    if !c.drafted && hive_keeps_out(camp, c, to) {
        w.stop(c.id);
    } else {
        w.walk_to(c.id, to, speed);
    }
}

/// Drops tasks a hive or an allowed area now rules out; fleeing, a fight already joined and a sleeper are left be.
fn leave_zone(camp: &mut Camp, w: &mut dyn World) {
    if camp.areas.list.is_empty() && !camp.infest_sites.iter().any(|s| s.kind == SiteKind::Hive) {
        return;
    }
    for i in 0..camp.colonists.len() {
        let c = &camp.colonists[i];
        let Some(t) = c.task.as_ref() else { continue };
        // The panic switch wakes who sleeps outside the safe area, but no patient.
        let woken = c.asleep && !c.sick && camp.areas.panic && t.stages.iter().any(|s| areas::outside(camp, c, s.at));
        if c.asleep && !woken || matches!(t.kind, TaskKind::Flee | TaskKind::Job(JobKey::Defend { .. })) {
            continue;
        }
        let job_at = match &t.kind {
            TaskKind::Job(key) => camp.rt.board.iter().find(|j| j.key == *key).map(|j| j.at),
            _ => None,
        };
        let lifted = areas::lifted(camp, c);
        let stages = if lifted { hive_barred(camp, c, &t.stages) } else { barred(camp, c, &t.stages) };
        if stages || (!c.drafted && job_at.is_some_and(|at| if lifted { hive_keeps_out(camp, c, at) } else { keeps_out(camp, c, at) })) {
            let id = c.id;
            camp.abort(i);
            if std::mem::take(&mut camp.colonists[i].asleep) {
                let _ = w.sleep(id, None);
            }
            w.stop(id);
        }
    }
}

pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    leave_zone(camp, w);
    for i in 0..camp.colonists.len() {
        let Some(TaskKind::Job(JobKey::ClearSite { site, .. })) = camp.colonists[i].task.as_ref().map(|t| &t.kind) else { continue };
        if !camp.infest_sites.iter().any(|s| s.id == *site && wanted(s, &camp.rt.infest_rules)) {
            camp.abort(i);
        }
    }
    for k in 0..camp.infest_sites.len() {
        let mut site = camp.infest_sites[k].clone();
        if site.party == [None, None] {
            camp.infest_sites[k].gathered = false;
            continue;
        }
        let mut members = Vec::new();
        for slot in 0..site.party.len() {
            let Some(id) = site.party[slot] else { continue };
            let held = holds(camp, id, site.id, slot).filter(|_| wanted(&site, &camp.rt.infest_rules));
            match held {
                Some(i) if camp.colonists[i].body.health_fraction() < RETREAT_HEALTH => {
                    camp.abort(i);
                    if let Ok(cell) = gather_cell(camp, i, w, site.pos) {
                        camp.colonists[i].task = Some(Task::new(TaskKind::Loiter, vec![Stage::new(cell, Action::Watch)], vec![], now));
                    }
                    site.party[slot] = None;
                }
                Some(i) => members.push(i),
                None => site.party[slot] = None,
            }
        }
        let full = site.party.iter().take(slots_needed(site.kind)).all(Option::is_some);
        if !full {
            for &i in &members {
                if site.gathered && on_site(camp, i, site.id) {
                    if let Ok(stage) = wait_stage(camp, i, w, site.pos) {
                        set_stages(camp, i, vec![stage], now);
                    }
                }
                camp.colonists[i].status = Reason::NeedsTwoGuards.line();
            }
            site.gathered = false;
        } else if !site.gathered {
            let ready = |&i: &usize| on_site(camp, i, site.id) && w.colonist_pos(camp.colonists[i].id).is_some_and(|at| distance(at, site.pos) <= GATHER_REACH + 1.0);
            if members.iter().all(ready) {
                site.gathered = true;
                for &i in &members {
                    let stages = advance_stages(camp, i, w, &site);
                    set_stages(camp, i, stages, now);
                }
            }
        }
        camp.infest_sites[k].party = site.party;
        camp.infest_sites[k].gathered = site.gathered;
    }
}

pub(crate) fn near_hive(camp: &Camp, at: Pos) -> bool {
    let reach = i64::from(KEEP_OUT_RADIUS).pow(2);
    let near = |p: Pos| (0..3).map(|k| (i64::from(p[k]) - i64::from(at[k])).pow(2)).sum::<i64>() <= reach;
    camp.infest_sites.iter().any(|s| s.kind == SiteKind::Hive && near(s.pos))
}

pub(crate) fn hive_keeps_out(camp: &Camp, c: &Colonist, at: Pos) -> bool {
    !c.guards() && near_hive(camp, at)
}

/// Whether `at` is by a hive a civilian keeps away from, or outside the allowed area of `c`.
pub(crate) fn keeps_out(camp: &Camp, c: &Colonist, at: Pos) -> bool {
    hive_keeps_out(camp, c, at) || areas::outside(camp, c, at)
}

pub(crate) fn hive_insect(camp: &Camp, t: &Creature) -> bool {
    INSECTS.contains(&t.kind.as_str()) && near_hive(camp, block_of(t.pos))
}

/// Outbreaks whose last hive is gone; the adapter rewards each once no insect of it lives.
pub fn hiveless(camp: &Camp) -> Vec<Open> {
    let stands = |n: u32| camp.infest_sites.iter().any(|s| s.kind == SiteKind::Hive && s.outbreak == Some(n));
    camp.infest.open.iter().filter(|o| !stands(o.outbreak)).copied().collect()
}

/// The reward for a finished outbreak, once: a thought for everyone and XP for the guards.
pub fn reward(camp: &mut Camp, outbreak: u32, now: u64) -> bool {
    let before = camp.infest.open.len();
    camp.infest.open.retain(|o| o.outbreak != outbreak);
    if camp.infest.open.len() == before {
        return false;
    }
    for i in 0..camp.colonists.len() {
        let c = &mut camp.colonists[i];
        c.thoughts.add(&DEFEATED_INFESTATION, now, &c.traits);
        if c.hired == Some(Work::Guard) {
            camp.gain(i, Work::Guard, GUARD_XP, now);
        }
    }
    true
}

pub(crate) fn describe(job: &Job) -> Line {
    line!("job.foundry_settlements.clear_site", "Clear hive site at %s", crate::core::line::coords(job.at))
}
