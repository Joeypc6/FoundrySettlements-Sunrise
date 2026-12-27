//! RAIDS R5: guards and civilians during a raid (threats from the raid roster, guards stay up and
//! double up, alerts, rally, civilians shelter).

use super::camp::{Camp, DirectOrder, HUNGRY, STARVING, Task, TaskKind, block_of, idle};
use super::hostility::Response;
use super::jobs::{Action as Step, JobKey, Stage};
use super::permissions::Action;
use super::{ColonistId, Creature, Line, Pos, Vec3, Work, World, dist2, modules, raids};
use crate::line;
use std::collections::HashMap;

/// Raiders this close to a building (over the ground) are the colony's threats.
pub const ROSTER_REACH: i32 = 80;
/// How many guards an alert calls (RM:894-918).
pub const ALERTED: usize = 4;
/// Guards this close to the raiders' previous target building answer its change.
pub const TARGET_REACH: i32 = 75;
/// Guards this close to a door being broken answer it.
pub const DOOR_REACH: i32 = 100;
/// An alert nobody could reach lapses after this.
const ALERT_TICKS: u64 = 1200;
/// How long an alerted guard watches the point once there.
const ALERT_WATCH: u64 = 100;
/// How long a rally lasts.
pub const RALLY_TICKS: u64 = 2400;
/// A rallied guard fights what is this close to the rally point.
const RALLY_FIGHT: f64 = 16.0;
/// A holding guard fights what is this close to its post.
const HOLD_FIGHT: f64 = 8.0;

/// Runtime only: a reload drops alerts and the rally.
#[derive(Clone, Debug, Default)]
pub struct DefenceRt {
    /// The handles of the raid's raiders among `rt.threats`.
    pub raiders: Vec<u64>,
    /// An alerted guard's temporary patrol point and when it lapses.
    pub alerts: HashMap<ColonistId, (Pos, u64)>,
    /// The rally point and its end.
    pub rally: Option<(Pos, u64)>,
}

/// The one test of whether a creature is a threat (ANIMALS' `is_threat` filter replaces this body).
fn is_threat(c: &Creature) -> bool {
    c.hostile
}

/// After the camp's threat scan: appends the raid's raiders and the downed near the buildings to `rt.threats`.
pub fn threats(camp: &mut Camp, w: &dyn World) {
    camp.rt.defence.raiders.clear();
    // The downed stay in sight after their raid is over, or nobody would fetch them.
    let roster = camp.raids.active.iter().flat_map(|r| &r.points).flat_map(|p| &p.members).map(|m| m.uuid);
    let party = camp.rt.pvp.siege.iter().flat_map(|s| s.party.iter().copied());
    let mut uuids: Vec<u128> = roster.chain(party).chain(camp.raid_ai.fates.downed.iter().map(|d| d.uuid)).collect();
    uuids.sort_unstable();
    uuids.dedup();
    if uuids.is_empty() {
        return;
    }
    let places: Vec<Pos> = raids::buildings(camp).iter().map(|s| s.at).chain(camp.hall).collect();
    let near = |at: Vec3| {
        let p = block_of(at);
        places.iter().any(|b| {
            let (dx, dz) = (i64::from(p[0] - b[0]), i64::from(p[2] - b[2]));
            dx * dx + dz * dz <= i64::from(ROSTER_REACH) * i64::from(ROSTER_REACH)
        })
    };
    let found: Vec<Creature> = uuids.into_iter().filter_map(|u| w.raider_creature(u)).filter(|c| is_threat(c) && near(c.pos)).collect();
    for c in found {
        camp.rt.defence.raiders.push(c.handle);
        if !camp.rt.threats.iter().any(|t| t.handle == c.handle) {
            camp.rt.threats.push(c);
        }
    }
}

/// Whether guard `i` stays up now (a raid is on, or it was rallied or alerted).
pub fn guard_up(camp: &Camp, i: usize) -> bool {
    camp.under_attack() || camp.rt.defence.rally.is_some() || camp.rt.defence.alerts.contains_key(&camp.colonists[i].id)
}

fn kind(camp: &Camp, i: usize) -> Option<&TaskKind> {
    camp.colonists[i].task.as_ref().map(|t| &t.kind)
}

/// What neither a guard's call nor sheltering takes a colonist away from.
fn committed(camp: &Camp, i: usize) -> bool {
    matches!(camp.colonists[i].order, Some(DirectOrder::MoveTo(_)))
        || match kind(camp, i) {
            Some(TaskKind::Order | TaskKind::Flee | TaskKind::Eat) => true,
            Some(TaskKind::Job(JobKey::Rescue { .. } | JobKey::FeedPatient { .. } | JobKey::Treat { .. } | JobKey::Operate { .. })) => true,
            Some(TaskKind::Job(key)) => super::fire_fighting::is_fire_work(key),
            _ => false,
        }
}

/// Stands colonist `i` at `at` until something else takes it.
fn stand(camp: &mut Camp, i: usize, at: Pos, status: Line, now: u64) {
    let there = camp.colonists[i].task.as_ref().is_some_and(|t| t.kind == TaskKind::Post && t.stages.front().is_some_and(|s| s.at == at));
    if !there {
        camp.abort(i);
        camp.colonists[i].task = Some(Task::new(TaskKind::Post, vec![Stage::new(at, Step::Hold)], vec![], now));
    }
    camp.colonists[i].status = status;
}

fn leave_post(camp: &mut Camp, i: usize) {
    if kind(camp, i) == Some(&TaskKind::Post) {
        camp.abort(i);
        camp.colonists[i].status = idle();
    }
}

pub(crate) fn wake(camp: &mut Camp, i: usize, w: &mut dyn World) {
    if camp.colonists[i].asleep || kind(camp, i) == Some(&TaskKind::Sleep) {
        let _ = w.sleep(camp.colonists[i].id, None);
        camp.colonists[i].asleep = false;
        camp.abort(i);
        camp.colonists[i].status = idle();
    }
}

/// Doctors stay on duty during raids unless `raid_doctors_shelter` is on.
fn is_doctor(c: &super::camp::Colonist) -> bool {
    c.child_until.is_none() && (c.hired == Some(Work::Doctor) || c.priorities.get(Work::Doctor) == Some(1))
}

/// Whether a patient is inside a shelter or hospital (where doctors take new patients during a raid).
pub(crate) fn in_shelter(camp: &Camp, c: &super::camp::Colonist, pos: Pos) -> bool {
    if c.asleep || matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Post | TaskKind::Sleep)) {
        return true;
    }
    let near = |b: Pos| (pos[0] - b[0]).abs() <= 4 && (pos[2] - b[2]).abs() <= 4 && (pos[1] - b[1]).abs() <= 2;
    c.bed.is_some_and(near) || camp.hospital_beds().into_iter().any(near)
}

/// Civilian `i` during a raid: true when it shelters (this gave it the walk home; nothing else is
/// planned for it, and its stage runs).
pub fn shelter(camp: &mut Camp, i: usize, w: &mut dyn World, now: u64) -> bool {
    let c = &camp.colonists[i];
    if c.hired == Some(Work::Guard) {
        return false;
    }
    if !camp.under_attack() || camp.response_of(c) == Response::Ignore {
        leave_post(camp, i);
        return false;
    }
    if !camp.rt.raid_settings.doctors_shelter && is_doctor(c) {
        leave_post(camp, i);
        return false;
    }
    if c.guards() || c.sick || committed(camp, i) || matches!(kind(camp, i), Some(TaskKind::Job(JobKey::Defend { .. }))) {
        return false;
    }
    let need_food = if camp.colonists[i].asleep { STARVING } else { HUNGRY };
    if camp.colonists[i].hunger < need_food {
        if let Some(task) = camp.plan_eat(i, w, now) {
            wake(camp, i, w);
            camp.abort(i);
            camp.colonists[i].task = Some(task);
            camp.colonists[i].status = line!("status.foundry_settlements.eating", "Eating");
            return true;
        }
    }
    let status = line!("status.foundry_settlements.sheltering", "Sheltering at home");
    if camp.bedtime(i, w) {
        if kind(camp, i) == Some(&TaskKind::Sleep) {
            return true;
        }
        if let Some(task) = camp.plan_sleep(i, now) {
            camp.abort(i);
            camp.colonists[i].task = Some(task);
            camp.colonists[i].status = status;
            return true;
        }
    }
    let bed = camp.colonists[i].bed.filter(|b| camp.rt.beds.contains(b));
    // A home under a hive is no shelter.
    let Some(home) = [bed, camp.hall, Some(camp.center)].into_iter().flatten().find(|&p| !super::infest::keeps_out(camp, &camp.colonists[i], p)) else {
        leave_post(camp, i);
        return false;
    };
    wake(camp, i, w);
    stand(camp, i, home, status, now);
    true
}

/// A hired guard that can answer a call now.
fn ready(camp: &Camp, i: usize, w: &dyn World) -> bool {
    let c = &camp.colonists[i];
    c.hired == Some(Work::Guard) && camp.response_of(c) == Response::Attack && !c.sick && c.mind.active.is_none() && !camp.rt.downed.contains(&c.id) && !camp.off_board(i) && w.colonist_pos(c.id).is_some()
}

/// The post of a guard whose hut is set to hold.
fn held_post(camp: &Camp, i: usize) -> Option<Pos> {
    let id = camp.colonists[i].workplace?;
    let hut = camp.workplaces.iter().find(|h| h.id == id)?;
    (modules::get(camp, id, "stance") == "hold").then_some(hut.station)
}

/// The four nearest guards within `reach` of `around` patrol to `point` (the raiders' target changed,
/// or a door is being broken).
pub fn alert(camp: &mut Camp, w: &dyn World, around: Pos, point: Pos, reach: i32) {
    let now = w.time();
    let limit = f64::from(reach) * f64::from(reach);
    let mut near: Vec<(f64, ColonistId)> = (0..camp.colonists.len())
        .filter(|&i| ready(camp, i, w) && held_post(camp, i).is_none())
        .filter_map(|i| {
            let id = camp.colonists[i].id;
            let d = dist2(w.colonist_pos(id)?, around);
            (d <= limit).then_some((d, id))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_, id) in near.into_iter().take(ALERTED) {
        camp.rt.defence.alerts.insert(id, (point, now + ALERT_TICKS));
    }
}

/// `/foundry rally`: the guards come to `at` for [`RALLY_TICKS`]; how many, or None without the right.
pub fn rally(camp: &mut Camp, player: u128, at: Pos, now: u64) -> Option<usize> {
    if !camp.permissions.can(player, camp.owner, Action::RallyGuards) {
        return None;
    }
    camp.rt.defence.rally = Some((at, now + RALLY_TICKS));
    Some((0..camp.colonists.len()).filter(|&i| camp.colonists[i].hired == Some(Work::Guard) && held_post(camp, i).is_none()).count())
}

/// Whether guard `i` is fighting something within `reach` of `post`.
fn fighting_near(camp: &Camp, i: usize, post: Pos, reach: f64) -> bool {
    let Some(TaskKind::Job(JobKey::Defend { target })) = kind(camp, i) else { return false };
    camp.rt.threats.iter().any(|t| t.handle == *target && dist2(t.pos, post) <= reach * reach)
}

fn fight(camp: &mut Camp, i: usize, threat: &Creature, now: u64) {
    let key = JobKey::Defend { target: threat.handle };
    camp.abort(i);
    // A target somebody already holds keeps its one claim: this guard doubles up beside them.
    camp.rt.claims.entry(key.clone()).or_insert(camp.colonists[i].id);
    camp.colonists[i].task = Some(Task::new(TaskKind::Job(key), vec![Stage::new(block_of(threat.pos), Step::Attack { target: threat.handle })], vec![], now));
    camp.colonists[i].status = line!("status.foundry_settlements.fighting", "Fighting the %s", super::Arg::entity(&threat.kind));
}

/// The nearest to `from` of the threats `pick` takes, a downed raider the prison wants left out.
fn nearest(camp: &Camp, w: &dyn World, from: Vec3, pick: impl Fn(&Creature) -> bool) -> Option<Creature> {
    camp.rt
        .threats
        .iter()
        .filter(|t| pick(t) && !camp.sparing(w, t))
        .min_by(|a, b| dist2(from, block_of(a.pos)).total_cmp(&dist2(from, block_of(b.pos))))
        .cloned()
}

/// After the job dispatch: surplus guards double up, alerts and rally move patrols.
pub fn assign(camp: &mut Camp, w: &mut dyn World) {
    let now = w.time();
    if camp.rt.defence.rally.is_some_and(|r| now >= r.1) {
        camp.rt.defence.rally = None;
    }
    camp.rt.defence.alerts.retain(|_, a| now < a.1);
    for i in 0..camp.colonists.len() {
        if camp.colonists[i].hired != Some(Work::Guard) {
            continue;
        }
        if !guard_up(camp, i) {
            leave_post(camp, i);
            continue;
        }
        if !ready(camp, i, w) {
            continue;
        }
        wake(camp, i, w);
        if committed(camp, i) || kind(camp, i) == Some(&TaskKind::Gear) {
            continue;
        }
        command(camp, i, w, now);
    }
}

/// What a ready guard does now: hold its post, else answer the rally, else an alert, else join a fight.
fn command(camp: &mut Camp, i: usize, w: &dyn World, now: u64) {
    let id = camp.colonists[i].id;
    let Some(pos) = w.colonist_pos(id) else { return };
    if let Some(post) = held_post(camp, i) {
        if !fighting_near(camp, i, post, HOLD_FIGHT) {
            stand(camp, i, post, line!("status.foundry_settlements.holding_post", "Holding the post"), now);
        }
        return;
    }
    if let Some((point, _)) = camp.rt.defence.rally {
        if fighting_near(camp, i, point, RALLY_FIGHT) {
            return;
        }
        match nearest(camp, w, pos, |t| dist2(t.pos, point) <= RALLY_FIGHT * RALLY_FIGHT) {
            Some(threat) => fight(camp, i, &threat, now),
            None => stand(camp, i, point, line!("status.foundry_settlements.rallying", "Answering the rally"), now),
        }
        return;
    }
    if matches!(kind(camp, i), Some(TaskKind::Job(JobKey::Defend { .. }))) {
        return;
    }
    if let Some((point, until)) = camp.rt.defence.alerts.get(&id).copied() {
        if dist2(pos, point) <= 4.0 {
            camp.rt.defence.alerts.insert(id, (point, until.min(now + ALERT_WATCH)));
        }
        stand(camp, i, point, line!("status.foundry_settlements.answering_alert", "Answering an alert"), now);
        return;
    }
    match nearest(camp, w, pos, |t| camp.rt.defence.raiders.contains(&t.handle)) {
        Some(threat) => fight(camp, i, &threat, now),
        None => leave_post(camp, i),
    }
}
