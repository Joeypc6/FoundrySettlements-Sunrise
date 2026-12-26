//! #192: drafting. A drafted colonist drops its work and needs, holds a post and obeys move, attack and rescue orders.

use super::camp::{Camp, DANGER, Task, TaskKind, block_of};
use super::caravan::distance_2d;
use super::caravan_travel::LEFT_BEHIND;
use super::jobs::{Action, Detail, Job, JobKey, Stage};
use super::permissions::Rank;
use super::{ColonistId, Line, Pos, Vec3, World, dist2, ranged};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A drafted colonist farther than this from where the order points does not take it.
pub const ORDER_REACH: f64 = 64.0;
/// Ticks between two draft requests of one player.
pub const ORDER_GAP: u64 = 4;
/// The item used to draft colonists and issue orders to drafted squads.
pub const COMMAND_BATON: &str = "foundry_settlements:command_baton";

pub fn is_baton(item: Option<&str>) -> bool {
    item == Some(COMMAND_BATON)
}

pub fn is_order_item(item: Option<&str>) -> bool {
    item.is_none() || is_baton(item)
}
/// A melee fighter drops a chase this far from its post.
const LEASH: f64 = 2.0 * DANGER;
/// Squared distance at which a post counts as reached.
const ARRIVED: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DraftOrder {
    Hold(Pos),
    Attack { uuid: u128, #[serde(default)] handle: u64 },
    Rescue(ColonistId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotAllowed,
    CannotDraft,
    NoViolence,
    NobodyDrafted,
    NoBed,
}

impl Refusal {
    pub fn line(self) -> Line {
        match self {
            Refusal::NotAllowed => line!("message.foundry_settlements.draft_not_allowed", "Your rank may not draft the people of this colony."),
            Refusal::CannotDraft => line!("message.foundry_settlements.draft_cannot", "They cannot be drafted now."),
            Refusal::NoViolence => line!("message.foundry_settlements.draft_no_violence", "Their past makes them incapable of violence: they cannot be drafted."),
            Refusal::NobodyDrafted => line!("message.foundry_settlements.draft_nobody", "No drafted colonist is close enough."),
            Refusal::NoBed => line!("message.foundry_settlements.draft_no_bed", "There is no free bed to carry them to."),
        }
    }
}

/// One request per player every [`ORDER_GAP`] ticks.
#[derive(Clone, Debug, Default)]
pub struct OrderGate(HashMap<u128, u64>);

impl OrderGate {
    pub fn pass(&mut self, player: u128, now: u64) -> bool {
        if self.0.get(&player).is_some_and(|&at| now >= at && now < at + ORDER_GAP) {
            return false;
        }
        self.0.retain(|_, at| now >= *at && now < *at + ORDER_GAP);
        self.0.insert(player, now);
        true
    }
}

impl Camp {
    /// Whether `player` may draft and command here (rule `draft_permission_rank`); `bypass` is an operator's.
    pub fn may_draft(&self, player: u128, bypass: bool) -> bool {
        let least = Rank::parse(&self.rt.rules.draft_permission_rank).unwrap_or(Rank::Officer);
        bypass || self.permissions.rank_of(player, self.owner).at_least(least)
    }

    pub(crate) fn ready_to_throw(&self, i: usize) -> bool {
        let c = &self.colonists[i];
        c.drafted && self.can_draft(i) && !c.asleep
            && c.task.as_ref().is_none_or(|task| task.kind == TaskKind::Draft
                && task.stages.front().is_some_and(|stage| matches!(stage.action, Action::Hold)))
    }

    pub fn can_draft(&self, i: usize) -> bool {
        let c = &self.colonists[i];
        !c.incapable_of_violence() && c.prisoner.is_none() && c.leaving.is_none() && !c.is_child(self.rt.last_tick.unwrap_or(0)) && c.mind.active.is_none() && !self.rt.downed.contains(&c.id) && !self.colonist_away_on_pvp(i)
    }

    /// Prisoners, wardens on a round, the drafted and those in a fight take nothing off the job board.
    pub(crate) fn off_board(&self, i: usize) -> bool {
        self.jail_busy(i) || self.colonists[i].drafted || self.colonist_away_on_caravan(i) || self.caravan_leader(i).is_some() || self.colonist_away_on_pvp(i) || self.brawls(self.colonists[i].id)
    }

    /// Why `player` may not draft (`on`) or release this colonist now.
    pub fn draft_refusal(&self, player: u128, id: ColonistId, on: bool, bypass: bool) -> Option<Refusal> {
        if !self.may_draft(player, bypass) {
            return Some(Refusal::NotAllowed);
        }
        let Some(i) = self.index(id) else { return Some(Refusal::CannotDraft) };
        if on && self.colonists[i].incapable_of_violence() {
            return Some(Refusal::NoViolence);
        }
        (on && !self.can_draft(i)).then_some(Refusal::CannotDraft)
    }

    pub fn draft(&mut self, player: u128, id: ColonistId, on: bool, bypass: bool) -> Result<(), Refusal> {
        if let Some(why) = self.draft_refusal(player, id, on, bypass) {
            return Err(why);
        }
        let i = self.index(id).ok_or(Refusal::CannotDraft)?;
        if !on {
            self.undraft(i);
            return Ok(());
        }
        if !self.colonists[i].drafted {
            self.abort(i);
            self.colonists[i].drafted = true;
            self.colonists[i].duty = None;
            self.colonists[i].status = holding();
        }
        Ok(())
    }

    pub(crate) fn undraft(&mut self, i: usize) {
        if !self.colonists[i].drafted {
            return;
        }
        self.colonists[i].drafted = false;
        self.colonists[i].draft_order = None;
        self.abort(i);
        self.colonists[i].status = super::camp::idle();
    }

    /// A click on `block` may be a move order only with the block and a drafted colonist within [`ORDER_REACH`] of the player at `at`.
    pub fn takes_move_click(&self, player: u128, bypass: bool, at: Vec3, block: Pos, locate: impl Fn(u128) -> Option<Vec3>) -> bool {
        dist2(at, block) <= ORDER_REACH * ORDER_REACH
            && self.may_draft(player, bypass)
            && self.colonists.iter().any(|c| c.drafted && locate(c.uuid).is_some_and(|p| ranged::apart(p, at) <= ORDER_REACH))
    }

    /// A click on a creature at `target` may be an order only with a drafted colonist within [`ORDER_REACH`] of the player at `at` and of `target`.
    pub fn takes_entity_click(
        &self,
        player: u128,
        bypass: bool,
        at: Vec3,
        target: Vec3,
        colonist: Option<u128>,
        locate: impl Fn(u128) -> Option<Vec3>,
    ) -> bool {
        ranged::apart(at, target) <= ORDER_REACH
            && self.may_draft(player, bypass)
            && colonist.is_none_or(|u| self.by_uuid(u).is_some_and(|id| self.colonist_downed(id)))
            && self.colonists.iter().any(|c| {
                c.drafted
                    && locate(c.uuid)
                        .is_some_and(|p| ranged::apart(p, at) <= ORDER_REACH && ranged::apart(p, target) <= ORDER_REACH)
            })
    }

    /// The drafted colonists who can take an order pointing at `at`.
    fn squad(&self, w: &dyn World, at: Pos) -> Vec<usize> {
        (0..self.colonists.len())
            .filter(|&i| self.colonists[i].drafted && w.colonist_pos(self.colonists[i].id).is_some_and(|p| dist2(p, at) <= ORDER_REACH * ORDER_REACH))
            .collect()
    }

    fn draft_order(&mut self, i: usize, order: DraftOrder) {
        self.abort(i);
        let (id, target) = (self.colonists[i].id, if let DraftOrder::Attack { uuid, .. } = order { Some(uuid) } else { None });
        self.rt.gear.aims.retain(|a| a.who != id || Some(a.target) == target);
        self.colonists[i].draft_order = Some(order);
    }

    pub fn order_move(&mut self, w: &dyn World, player: u128, to: Pos, bypass: bool) -> Result<usize, Refusal> {
        if !self.may_draft(player, bypass) {
            return Err(Refusal::NotAllowed);
        }
        let squad = self.squad(w, to);
        for &i in &squad {
            self.draft_order(i, DraftOrder::Hold(to));
        }
        if squad.is_empty() { Err(Refusal::NobodyDrafted) } else { Ok(squad.len()) }
    }

    /// The caller has checked that the creature with `uuid` is hostile.
    pub fn order_attack(&mut self, w: &dyn World, player: u128, uuid: u128, bypass: bool) -> Result<usize, Refusal> {
        if !self.may_draft(player, bypass) {
            return Err(Refusal::NotAllowed);
        }
        let target = w.raider_creature(uuid).ok_or(Refusal::NobodyDrafted)?;
        let squad = self.squad(w, block_of(target.pos));
        for &i in &squad {
            self.draft_order(i, DraftOrder::Attack { uuid, handle: target.handle });
        }
        if squad.is_empty() {
            return Err(Refusal::NobodyDrafted);
        }
        if !self.rt.threats.iter().any(|t| t.handle == target.handle) {
            self.rt.threats.push(target);
        }
        Ok(squad.len())
    }

    /// The nearest drafted colonist carries the downed `patient` to a bed.
    pub fn order_rescue(&mut self, w: &dyn World, player: u128, patient: ColonistId, bypass: bool) -> Result<ColonistId, Refusal> {
        if !self.may_draft(player, bypass) {
            return Err(Refusal::NotAllowed);
        }
        let p = self.index(patient).filter(|_| self.rt.downed.contains(&patient)).ok_or(Refusal::CannotDraft)?;
        let at = w.colonist_pos(patient).ok_or(Refusal::CannotDraft)?;
        self.rescue_dest(&self.colonists[p], block_of(at)).ok_or(Refusal::NoBed)?;
        let nearest = self
            .squad(w, block_of(at))
            .into_iter()
            .filter(|&i| !self.colonists[i].incapable(super::Work::Doctor))
            .filter_map(|i| Some((i, dist2(w.colonist_pos(self.colonists[i].id)?, block_of(at)))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .ok_or(Refusal::NobodyDrafted)?
            .0;
        if let Some(other) = self.rt.claims.get(&JobKey::Rescue { patient: patient.0 }).copied().and_then(|c| self.index(c)) {
            self.abort(other);
        }
        self.rt.backoff.remove(&JobKey::Rescue { patient: patient.0 });
        self.draft_order(nearest, DraftOrder::Rescue(patient));
        Ok(self.colonists[nearest].id)
    }

    /// Keeps the creatures ordered to be attacked among the threats, wherever they are.
    pub(crate) fn draft_threats(&mut self, w: &dyn World) {
        for c in &mut self.colonists {
            if let Some(DraftOrder::Attack { uuid, handle }) = &mut c.draft_order {
                if let Some(creature) = w.raider_creature(*uuid) {
                    *handle = creature.handle;
                    if !self.rt.threats.iter().any(|t| t.handle == creature.handle) {
                        self.rt.threats.push(creature);
                    }
                }
            }
        }
    }

    pub(crate) fn draft_step(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) {
        let id = self.colonists[i].id;
        if std::mem::take(&mut self.colonists[i].asleep) {
            let _ = w.sleep(id, None);
            self.abort(i);
        }
        if self.gear_aiming(id) {
            w.stop(id);
            return;
        }
        let here = block_of(pos);
        let mut order = *self.colonists[i].draft_order.get_or_insert(DraftOrder::Hold(here));
        let done = match order {
            DraftOrder::Attack { handle, .. } => !self.rt.threats.iter().any(|t| t.handle == handle),
            DraftOrder::Rescue(patient) => {
                !self.rt.downed.contains(&patient)
                    || self.rt.backoff.contains_key(&JobKey::Rescue { patient: patient.0 })
                    || self.index(patient).is_none_or(|p| self.colonists[p].asleep)
            }
            DraftOrder::Hold(_) => false,
        };
        if done {
            order = DraftOrder::Hold(here);
            self.colonists[i].draft_order = Some(order);
            self.abort(i);
        }
        match order {
            DraftOrder::Hold(post) => self.hold(i, w, pos, post, now),
            DraftOrder::Attack { handle, .. } => {
                if self.fighting(i) != Some(handle) {
                    if let Some(target) = self.rt.threats.iter().find(|t| t.handle == handle).cloned() {
                        self.engage(i, &target, now);
                    }
                }
            }
            DraftOrder::Rescue(patient) => self.draft_rescue(i, w, patient, now),
        }
        self.run_stage(i, w, pos, now);
    }

    fn fighting(&self, i: usize) -> Option<u64> {
        match self.colonists[i].task.as_ref().map(|t| &t.kind) {
            Some(TaskKind::Job(JobKey::Defend { target })) => Some(*target),
            _ => None,
        }
    }

    /// Keeps a led colonist at its leader's side, fighting what comes close.
    pub(crate) fn escort_step(&mut self, i: usize, w: &mut dyn World, pos: Vec3, leader: u128, now: u64) {
        let here = block_of(pos);
        let post = self.caravan_ambush_site(i).unwrap_or_else(|| {
            w.player_pos(leader)
                .map(block_of)
                .filter(|&at| distance_2d(here, at) <= LEFT_BEHIND)
                .unwrap_or(here)
        });
        self.hold(i, w, pos, post, now);
        if self.colonists[i].task.as_ref().is_some_and(|t| t.kind == TaskKind::Draft) {
            self.colonists[i].status = line!("status.foundry_settlements.on_caravan", "On caravan");
        }
        self.run_stage(i, w, pos, now);
    }

    /// Walks to the post; there, or when cornered, fights what comes close.
    pub(crate) fn hold(&mut self, i: usize, w: &mut dyn World, pos: Vec3, post: Pos, now: u64) {
        let colonist = &self.colonists[i];
        let reach = ranged::weapon_for(&*w, colonist.id, &colonist.body, super::hand_use::threshold(&self.rt.rules))
            .filter(|_| !self.warded(i, now))
            .map(|bow| ranged::ShotSpec::for_weapon(ranged::is_crossbow(&*w, &bow)).range)
            .unwrap_or(DANGER);
        if let Some(target) = self.fighting(i) {
            let near_post = self.rt.threats.iter().any(|t| t.handle == target && dist2(t.pos, post) <= (reach + LEASH).powi(2));
            if near_post {
                return;
            }
            self.abort(i);
        }
        let arrived = dist2(pos, post) <= ARRIVED;
        let range = if arrived { reach } else { ranged::CORNERED };
        let threat = self
            .rt
            .threats
            .iter()
            .filter(|t| !self.sparing(&*w, t) && ranged::apart(t.pos, pos) <= range)
            .min_by(|a, b| ranged::apart(a.pos, pos).total_cmp(&ranged::apart(b.pos, pos)))
            .cloned();
        if let Some(threat) = threat {
            self.engage(i, &threat, now);
            return;
        }
        let there = self.colonists[i].task.as_ref().is_some_and(|t| t.kind == TaskKind::Draft && t.stages.back().is_some_and(|s| s.at == post));
        if !there {
            self.abort(i);
            let (mut stages, reserved) = self.draft_medicine(i, &*w, post);
            for (from, item, n) in &reserved {
                self.reserve(*from, item, *n);
            }
            stages.push(Stage::new(post, Action::Hold));
            self.colonists[i].task = Some(Task::new(TaskKind::Draft, stages, reserved, now));
            self.colonists[i].status = holding();
        }
    }

    fn draft_rescue(&mut self, i: usize, w: &mut dyn World, patient: ColonistId, now: u64) {
        let key = JobKey::Rescue { patient: patient.0 };
        if self.colonists[i].task.as_ref().is_some_and(|t| t.kind == TaskKind::Job(key.clone())) {
            return;
        }
        let job = self.index(patient).and_then(|p| {
            let at = block_of(w.colonist_pos(patient)?);
            let to = self.rescue_dest(&self.colonists[p], at)?;
            Some(Job { key: key.clone(), at, urgent: true, detail: Detail::Rescue { to } })
        });
        let task = job.filter(|job| !super::infest::civilian_keep_out(self, &self.colonists[i], job)).and_then(|job| self.stage_job(i, &job, &*w, now).ok());
        let Some(task) = task else {
            self.colonists[i].draft_order = None;
            return;
        };
        self.abort(i);
        self.rt.claims.insert(key, self.colonists[i].id);
        self.colonists[i].task = Some(task);
        self.colonists[i].status = line!("job.foundry_settlements.rescue", "Carry a downed colonist to a bed");
    }
}

fn holding() -> Line {
    line!("status.foundry_settlements.drafted", "Drafted")
}
