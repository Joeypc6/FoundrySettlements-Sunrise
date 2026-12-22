//! Players carrying people and corpses (Carry On, `specs/integrations/carryon.md`). Plain camp rules; the
//! adapter (`engine/carryon.rs`) feeds them the Carry On events.

use super::body::DOWNED_BELOW;
use super::camp::{Camp, TaskKind, idle};
use super::crawl::Crawl;
use super::events::{Rescue, Role};
use super::jail::Duty;
use super::jobs::JobKey;
use super::permissions::Action;
use super::recreation::Pose;
use super::rules::CarryRules;
use super::{ColonistId, Pos, World, manhattan};
use crate::line;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MayCarry {
    Yes,
    NotYours,
    NotDowned,
    /// On no roster, or a stranger who is not down.
    NotCarryable,
    /// A corpse block no camp has a lying body for.
    Untracked,
    /// The `carry.*` rule of this kind is off.
    SwitchedOff(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetDown {
    /// Right-clicked a block: that block, which may be a bed, a cot or neither.
    Bed(Pos),
    Elsewhere,
    /// Out of the colony's dimension.
    OtherDimension,
    Discarded,
}

/// What an animal is to Foundry; any switched-on state lets Carry On lift it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Animal {
    pub downed: bool,
    pub corpse: bool,
    pub tamed: bool,
}

pub fn animal_allowed(rules: &CarryRules, a: Animal) -> bool {
    (a.downed && rules.animals_downed) || (a.corpse && rules.animal_corpses) || (a.tamed && rules.animals_tamed)
}

pub fn animal(camps: &[Camp], uuid: u128) -> Animal {
    Animal { downed: animal_downed(camps, uuid), corpse: animal_corpse(camps, uuid), tamed: animal_tamed(camps, uuid) }
}

// TODO: wire `animal_downed` to the animal states once they land.
fn animal_downed(_camps: &[Camp], _uuid: u128) -> bool {
    false
}

// TODO: wire `animal_corpse` to the animal states once they land.
fn animal_corpse(_camps: &[Camp], _uuid: u128) -> bool {
    false
}

// TODO: wire `animal_tamed` to the taming system once it lands.
fn animal_tamed(_camps: &[Camp], _uuid: u128) -> bool {
    false
}

/// What a player may do with the entity `uuid`, whichever colony it belongs to.
pub fn may_carry(camps: &[Camp], rules: &CarryRules, player: u128, uuid: u128, bypass: bool) -> MayCarry {
    camps
        .iter()
        .find_map(|c| match c.by_uuid(uuid) {
            Some(id) => Some(c.may_player_carry(rules, player, id, bypass)),
            None => c.may_player_carry_guest(rules, player, uuid, bypass),
        })
        .unwrap_or(MayCarry::NotCarryable)
}

/// What a player may do with the corpse block at `pos`.
pub fn may_carry_corpse(camps: &[Camp], rules: &CarryRules, player: u128, pos: Pos, bypass: bool) -> MayCarry {
    camps.iter().find_map(|c| c.may_player_carry_corpse(rules, player, pos, bypass)).unwrap_or(MayCarry::Untracked)
}

/// A player lifted the corpse block at `pos`. False when no camp has a body there.
pub fn corpse_picked_up(camps: &mut [Camp], player: u128, pos: Pos) -> bool {
    // One carry per player: a body still marked as theirs lost its carry, so it is laid again.
    for c in camps.iter_mut().flat_map(|c| &mut c.corpses).filter(|c| c.held_by == Some(player)) {
        c.held_by = None;
    }
    camps.iter_mut().any(|c| c.corpse_lifted(player, pos))
}

fn patient_of(key: &JobKey) -> Option<u32> {
    match key {
        JobKey::Rescue { patient } | JobKey::Treat { patient } | JobKey::FeedPatient { patient } | JobKey::Operate { patient, .. } => Some(*patient),
        _ => None,
    }
}

impl Camp {
    /// A colonist needs ManageHuts in its own colony; a prisoner only needs access to it.
    pub fn may_player_carry(&self, rules: &CarryRules, player: u128, id: ColonistId, bypass: bool) -> MayCarry {
        let Some(i) = self.index(id) else { return MayCarry::NotCarryable };
        let action = if self.colonists[i].prisoner.is_some() { Action::AccessHuts } else { Action::ManageHuts };
        if !self.permissions.can_with_bypass(player, self.owner, action, bypass) {
            return MayCarry::NotYours;
        }
        let c = &self.colonists[i];
        let down = self.colonist_downed(id);
        let (movable, key, on) = if c.prisoner.is_some() {
            (down || c.leaving.is_none(), "carry.prisoners", rules.prisoners)
        } else if down && c.capacities().consciousness < DOWNED_BELOW {
            (true, "carry.downed", rules.downed)
        } else {
            (down || (c.sick && c.asleep), "carry.disabled", rules.disabled)
        };
        match (movable, on) {
            (false, _) => MayCarry::NotDowned,
            (true, false) => MayCarry::SwitchedOff(key),
            (true, true) => MayCarry::Yes,
        }
    }

    /// `None`: not one of this camp's downed strangers.
    fn may_player_carry_guest(&self, rules: &CarryRules, player: u128, uuid: u128, bypass: bool) -> Option<MayCarry> {
        if !self.trade.guests.iter().any(|g| g.uuid == uuid && !g.leaving && matches!(g.role, Role::Survivor { .. })) {
            return None;
        }
        Some(if !self.permissions.can_with_bypass(player, self.owner, Action::ManageHuts, bypass) {
            MayCarry::NotYours
        } else if !rules.visitors {
            MayCarry::SwitchedOff("carry.visitors")
        } else {
            MayCarry::Yes
        })
    }

    fn lying_corpse(&self, pos: Pos) -> Option<usize> {
        self.corpses.iter().position(|c| c.placed && c.pos == pos && !self.corpse_aloft(c))
    }

    /// `None`: this camp has no body lying at `pos`. A body only needs access to the colony.
    fn may_player_carry_corpse(&self, rules: &CarryRules, player: u128, pos: Pos, bypass: bool) -> Option<MayCarry> {
        self.lying_corpse(pos)?;
        Some(if !self.permissions.can_with_bypass(player, self.owner, Action::AccessHuts, bypass) {
            MayCarry::NotYours
        } else if !rules.corpses {
            MayCarry::SwitchedOff("carry.corpses")
        } else {
            MayCarry::Yes
        })
    }

    fn corpse_lifted(&mut self, player: u128, pos: Pos) -> bool {
        let Some(k) = self.lying_corpse(pos) else { return false };
        self.corpses[k].held_by = Some(player);
        self.corpses[k].placed = false;
        let body = self.corpses[k].id;
        let of_body = |k: &JobKey| matches!(k, JobKey::Bury { corpse, .. } | JobKey::Undertake { corpse, .. } | JobKey::Strip { corpse } if *corpse == body);
        for j in 0..self.colonists.len() {
            if matches!(self.colonists[j].task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(k)) if of_body(k)) {
                self.abort(j);
                self.colonists[j].status = idle();
            }
        }
        self.rt.board.retain(|j| !of_body(&j.key));
        self.rt.corpse_lifted.push(body);
        true
    }

    /// The body `player` carried left their arms at `at`. False when this camp's players hold none.
    pub fn corpse_released(&mut self, player: u128, to: SetDown, at: Pos) -> bool {
        let Some(k) = self.corpses.iter().position(|c| c.held_by == Some(player)) else { return false };
        self.corpses[k].held_by = None;
        match to {
            SetDown::Bed(clicked) => {
                self.rt.corpse_delivered.push((self.corpses[k].id, clicked));
                self.corpses[k].pos = at;
                self.corpses[k].placed = true;
            }
            SetDown::Elsewhere => {
                self.corpses[k].pos = at;
                self.corpses[k].placed = true;
            }
            // Its block is taken away over there, and the next corpse pass lays it where it was lifted.
            SetDown::OtherDimension => {
                let name = self.corpses[k].name.clone();
                self.rt.jail.notes.push(line!("message.foundry_settlements.corpse_returned", "%s's body cannot leave this world and is back where it lay.", name));
            }
            SetDown::Discarded => {
                let body = self.corpses.remove(k);
                self.rt.jail.notes.push(line!("message.foundry_settlements.corpse_taken_away", "%s's body was taken away and is gone.", body.name.clone()));
                // Its memorial stands; the next corpse pass drops what it wore where it lay.
                self.rt.removals.push(body);
            }
        }
        true
    }

    /// A player lifted the downed stranger: no colonist keeps rescuing it. False when it is not one.
    pub fn guest_picked_up(&mut self, uuid: u128) -> bool {
        if !self.set_rescue(uuid, Rescue::Held) {
            return false;
        }
        self.rt.guest_set_down.retain(|(g, _)| *g != uuid);
        for c in &mut self.colonists {
            if matches!(c.duty, Some(Duty::Rescue { guest, .. }) if guest == uuid) {
                c.duty = None;
                c.status = idle();
            }
        }
        true
    }

    /// The stranger left the player's arms; a bed or cot is taken up on the next tick.
    pub fn guest_set_down(&mut self, uuid: u128, to: SetDown) -> bool {
        if !self.trade.guests.iter().any(|g| g.uuid == uuid && matches!(g.role, Role::Survivor { .. })) {
            return false;
        }
        match to {
            SetDown::Discarded => {
                self.guest_lost(uuid);
            }
            SetDown::OtherDimension => {}
            SetDown::Elsewhere | SetDown::Bed(_) => {
                self.set_rescue(uuid, Rescue::Down);
                if let SetDown::Bed(clicked) = to {
                    self.rt.guest_set_down.push((uuid, clicked));
                }
            }
        }
        true
    }

    fn set_rescue(&mut self, uuid: u128, to: Rescue) -> bool {
        let Some(g) = self.trade.guests.iter_mut().find(|g| g.uuid == uuid) else { return false };
        let Role::Survivor { rescue, .. } = &mut g.role else { return false };
        *rescue = to;
        g.missing = 0;
        true
    }

    /// A player lifted the colonist: it leaves its bed, and nobody keeps working on it.
    pub fn player_picked_up(&mut self, id: ColonistId) {
        let Some(i) = self.index(id) else { return };
        self.rt.set_down.retain(|(c, _)| *c != id);
        self.abort(i);
        self.colonists[i].asleep = false;
        self.colonists[i].sickbed = None;
        self.rt.carrying.retain(|(p, c)| *p != id && *c != id);
        self.rt.crawl.remove(&id);
        self.rt.jail.held.remove(&id);
        self.rt.board.retain(|j| patient_of(&j.key) != Some(id.0));
        for j in 0..self.colonists.len() {
            let c = &self.colonists[j];
            if matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Job(k)) if patient_of(k) == Some(id.0)) {
                self.abort(j);
                self.colonists[j].status = idle();
            }
            if matches!(self.colonists[j].duty, Some(Duty::Talk { prisoner, .. } | Duty::Feed { prisoner, .. }) if prisoner == id) {
                self.colonists[j].duty = None;
                self.colonists[j].status = idle();
            }
        }
    }

    /// The colonist left the player's arms at `at`. A thrown-away one is gone at once; any other waits for
    /// the tick that can see its entity again (`apply_set_downs`).
    pub fn player_set_down(&mut self, id: ColonistId, to: SetDown, at: Pos, now: u64) {
        let Some(i) = self.index(id) else { return };
        self.rt.set_down.retain(|(c, _)| *c != id);
        if to != SetDown::Discarded {
            self.rt.set_down.push((id, to));
            return;
        }
        let name = self.colonists[i].name.clone();
        self.rt.downed.retain(|d| *d != id);
        self.rt.crawl.remove(&id);
        // No body is left to bury: it went with the entity.
        if let Some(body) = self.died(id, "taken away", at, now) {
            self.corpses.retain(|c| c.id != body);
        }
        self.rt.jail.notes.push(line!("message.foundry_settlements.carried_away", "%s was taken away and is gone.", name));
    }

    /// The set-down entity is new (same UUID): protection, health, pose and the bed it was laid on.
    pub(crate) fn apply_set_downs(&mut self, w: &mut dyn World, now: u64) {
        for (uuid, clicked) in std::mem::take(&mut self.rt.guest_set_down) {
            if w.guest_pos(uuid).is_none() {
                self.rt.guest_set_down.push((uuid, clicked));
            } else if let Some(cot) = self.jail_cells().iter().find(|c| c.has_cot(clicked)).map(|c| c.cot) {
                if !self.held_cots(None).contains(&cot) {
                    self.jail_survivor(w, uuid, cot, now);
                }
            } else if let Some(bed) = self.free_bed_at(w, clicked, None) {
                self.rest_survivor(w, uuid, bed, now);
            }
        }
        for (id, to) in std::mem::take(&mut self.rt.set_down) {
            let Some(i) = self.index(id) else { continue };
            if w.colonist_pos(id).is_none() {
                self.rt.set_down.push((id, to));
                continue;
            }
            // A death in the player's arms could not reach the entity: send it again.
            self.rt.body_dead.retain(|d| *d != id);
            self.sync_body(i, w, now);
            if self.colonists[i].body.death().is_some() {
                continue;
            }
            w.stop(id);
            let down = self.rt.downed.contains(&id);
            if let SetDown::Bed(clicked) = to {
                let cot = self.jail_cells().iter().find(|c| c.has_cot(clicked)).map(|c| c.cot);
                let (sick, prisoner) = (self.colonists[i].sick, self.colonists[i].prisoner.is_some());
                if (down || (sick && !prisoner && cot.is_none())) && self.bed_down(i, w, clicked, now) {
                    continue;
                }
                if let Some(cot) = cot.filter(|cot| !self.held_cots(Some(id)).contains(cot)) {
                    if let Some(p) = self.colonists[i].prisoner.as_mut() {
                        p.cot = cot;
                    }
                }
            }
            if down {
                self.rt.crawl.insert(id, Crawl::new(now));
                w.set_move_speed(id, 0.0);
                w.set_pose(id, Pose::Lie as u8);
                w.set_downed_body(id, true, false);
            } else {
                w.set_pose(id, 0);
                w.set_downed_body(id, false, false);
                w.set_move_speed(id, self.colonists[i].capacities().move_speed());
            }
        }
    }

    /// The free bed at `clicked` for `who` (a stranger: `None`).
    fn free_bed_at(&self, w: &dyn World, clicked: Pos, who: Option<ColonistId>) -> Option<Pos> {
        // The scan keeps one position per bed, so the other half may have been clicked.
        let is_bed = w.block(clicked).id().is_some_and(|b| super::blueprint::acts_as(b).ends_with("_bed"));
        let beds = &self.rt.beds;
        let bed = beds.iter().copied().find(|b| *b == clicked).or_else(|| beds.iter().copied().find(|b| is_bed && manhattan(*b, clicked) == 1))?;
        let hospital = self.hospital_beds().contains(&bed);
        let colonist = self.colonists.iter().any(|c| Some(c.id) != who && (c.sickbed == Some(bed) || (!hospital && c.bed == Some(bed)) || (c.asleep && super::bed_convert::sleep_bed(c) == Some(bed))));
        let guest = self.trade.guests.iter().any(|g| matches!(g.role, Role::Survivor { rescue: Rescue::Resting { bed: b, .. }, .. } if b == bed));
        (!colonist && !guest).then_some(bed)
    }

    /// The colonist `i` was set on the block `clicked`: a free cot of this colony takes it prisoner, a
    /// free bed takes it as a patient. False when nothing is assigned.
    fn bed_down(&mut self, i: usize, w: &mut dyn World, clicked: Pos, now: u64) -> bool {
        let id = self.colonists[i].id;
        if let Some(cot) = self.jail_cells().iter().find(|c| c.has_cot(clicked)).map(|c| c.cot) {
            return self.cot_down(i, w, cot, now);
        }
        let Some(bed) = self.free_bed_at(w, clicked, Some(id)) else { return false };
        if self.colonists[i].prisoner.is_some() || w.lay_in_bed(id, bed).is_err() {
            return false;
        }
        let rescued = self.rt.downed.contains(&id);
        if !self.hospital_beds().contains(&bed) && !self.barred_bed(w, bed) && self.colonists[i].bed.is_none() {
            self.colonists[i].bed = Some(bed);
        }
        w.set_downed_body(id, false, false);
        self.settle_in_bed(i, bed, now);
        let name = self.colonists[i].name.clone();
        self.rt.jail.notes.push(line!("message.foundry_settlements.colonist_carried", "%s was carried to a bed.", name));
        if rescued {
            self.on_colonist_rescued_by(id, super::journal::Rescuer::Player, now);
        }
        true
    }

    fn cot_down(&mut self, i: usize, w: &mut dyn World, cot: Pos, now: u64) -> bool {
        let id = self.colonists[i].id;
        let mine = self.colonists[i].prisoner.as_ref().map(|p| p.cot);
        if mine != Some(cot) && self.held_cots(Some(id)).contains(&cot) {
            return false;
        }
        if let Some(p) = self.colonists[i].prisoner.as_mut() {
            p.cot = cot;
        } else if self.imprison(i, cot, now) {
            let name = self.colonists[i].name.clone();
            self.rt.jail.notes.push(line!("message.foundry_settlements.arrested", "%s was arrested and locked in a cell.", name));
        } else {
            return false;
        }
        if w.lay_in_bed(id, cot).is_ok() {
            w.set_downed_body(id, false, false);
        } else {
            w.place_colonist(id, [cot[0] as f64 + 0.5, cot[1] as f64 + 0.6, cot[2] as f64 + 0.5]);
            w.set_pose(id, Pose::Lie as u8);
            w.set_downed_body(id, true, false);
        }
        w.set_move_speed(id, 0.0);
        true
    }
}
