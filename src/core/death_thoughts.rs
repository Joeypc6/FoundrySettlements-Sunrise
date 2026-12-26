//! B-4: deaths, losses, witnesses and organ harvest as mood. Values are the colony sim's raw numbers (the
//! engine doubles them); source colony-sim wiki "Thoughts" unless a def says otherwise.
//! Every death of a colonist ends in [`Camp::died`], which calls [`Camp::on_colonist_died`]; a guest's
//! death calls [`Camp::on_guest_died`]. The "observed corpse" thought is thrown by
//! [`Camp::observe_corpses`] (`corpses.rs`, which also owns [`Camp::observed_corpse`]).

use super::camp::Camp;
use super::journal::Rescuer;
use super::people::{self, Trait};
use super::thoughts::{DAY, DEFAULT_MULT, ThoughtDef};
use super::{ColonistId, Pos};
use crate::line;

const fn def(key: &'static str, lang: &'static str, en: &'static str, raw: i32, days: f32, stack_limit: u8, stack_mult: f32, nullified_by: &'static [Trait]) -> ThoughtDef {
    ThoughtDef { key, lang, en, raw, span: (days * DAY as f32) as u64, stack_limit, stack_mult, nullified_by }
}

/// A colonist died: every colonist minds, a psychopath does not.
pub const COLONIST_DIED: ThoughtDef = def("colonist_died", "thought.foundry_settlements.colonist_died", "Colonist died", -3, 6.0, 5, 0.75, &[Trait::Psychopath]);
/// Within [`WITNESS_RADIUS`] of an ally's death (line of sight not checked).
pub const WITNESSED_ALLY_DEATH: ThoughtDef = def("witnessed_ally_death", "thought.foundry_settlements.witnessed_ally_death", "Witnessed ally death", -5, 2.0, 5, 0.75, &[Trait::Psychopath, Trait::Bloodlust]);
/// A guest dying in view: the wiki's outsider row (-3, one day, no stacking).
pub const WITNESSED_OUTSIDER_DEATH: ThoughtDef = def("witnessed_outsider_death", "thought.foundry_settlements.witnessed_outsider_death", "Witnessed outsider death", -3, 1.0, 1, DEFAULT_MULT, &[Trait::Psychopath, Trait::Bloodlust]);
/// Family does not exist yet (O11); B-corpses names the def (-6, 6 days, stack 1).
pub const WITNESSED_FAMILY_DEATH: ThoughtDef = def("witnessed_family_death", "thought.foundry_settlements.witnessed_family_death", "Witnessed family death", -6, 6.0, 1, DEFAULT_MULT, &[Trait::Psychopath, Trait::Bloodlust]);
pub const MY_FRIEND_DIED: ThoughtDef = def("my_friend_died", "thought.foundry_settlements.my_friend_died", "My friend died", -10, 20.0, 5, DEFAULT_MULT, &[Trait::Psychopath]);
pub const MY_RIVAL_DIED: ThoughtDef = def("my_rival_died", "thought.foundry_settlements.my_rival_died", "My rival died", 10, 10.0, 5, DEFAULT_MULT, &[]);
pub const MY_LOVER_DIED: ThoughtDef = def("my_lover_died", "thought.foundry_settlements.my_lover_died", "My lover died", -20, 30.0, 5, DEFAULT_MULT, &[Trait::Psychopath]);
pub const MY_FAMILY_DIED: ThoughtDef = def("my_family_died", "thought.foundry_settlements.my_family_died", "My family member died", -14, 30.0, 5, DEFAULT_MULT, &[Trait::Psychopath]);
/// A guest (wanderer, refugee, visitor, survivor) died in the camp's care.
pub const TRAVELER_DIED: ThoughtDef = def("traveler_died", "thought.foundry_settlements.traveler_died", "Traveler died", -12, 10.0, 5, DEFAULT_MULT, &[Trait::Psychopath]);
pub const COLONIST_LOST: ThoughtDef = def("colonist_lost", "thought.foundry_settlements.colonist_lost", "Colonist lost", -6, 6.0, 5, 0.75, &[Trait::Psychopath]);
pub const RESCUED: ThoughtDef = def("rescued", "thought.foundry_settlements.rescued", "Rescued", 18, 30.0, 5, 0.75, &[]);
pub const MY_FRIEND_LOST: ThoughtDef = def("my_friend_lost", "thought.foundry_settlements.my_friend_lost", "My friend lost", -10, 20.0, 5, DEFAULT_MULT, &[Trait::Psychopath]);
pub const MY_RIVAL_LOST: ThoughtDef = def("my_rival_lost", "thought.foundry_settlements.my_rival_lost", "My rival lost", 10, 10.0, 5, DEFAULT_MULT, &[]);
pub const COLONIST_BANISHED: ThoughtDef = def("colonist_banished", "thought.foundry_settlements.colonist_banished", "Colonist banished", -3, 6.0, 5, 0.75, &[]);
/// Colony thought of an organ harvest (stack 5, 0.75) [Thoughts/Organ harvesting].
pub const ORGAN_HARVESTED_COLONY: ThoughtDef = def("organ_harvested_colony", "thought.foundry_settlements.organ_harvested_colony", "Someone's organ was harvested", -5, 7.5, 5, 0.75, &[Trait::Psychopath, Trait::Bloodlust]);
/// The victim's thought [duration unsourced].
pub const ORGAN_HARVESTED_MINE: ThoughtDef = def("organ_harvested_mine", "thought.foundry_settlements.organ_harvested_mine", "My organ was harvested", -30, 7.5, 5, 0.75, &[]);
/// A Bloodlust doctor enjoys the operation.
pub const ENJOYED_OPERATION: ThoughtDef = def("enjoyed_operation", "thought.foundry_settlements.enjoyed_operation", "Enjoyed the operation", 4, 7.5, 1, DEFAULT_MULT, &[]);
pub const HELD_OFF_RAID: ThoughtDef = def("held_off_raid", "thought.foundry_settlements.held_off_raid", "We held off the raid", 3, 3.0, 1, DEFAULT_MULT, &[]);
pub const RAIDERS_BROKE_US: ThoughtDef = def("raiders_broke_us", "thought.foundry_settlements.raiders_broke_us", "Raiders broke us", -4, 3.0, 1, DEFAULT_MULT, &[]);
pub const RAID_PAID_OFF: ThoughtDef = def("raid_paid_off", "thought.foundry_settlements.raid_paid_off", "Our raid paid off", 3, 3.0, 1, DEFAULT_MULT, &[]);
pub const RAID_FAILED: ThoughtDef = def("raid_failed", "thought.foundry_settlements.raid_failed", "Our raid failed", -4, 3.0, 1, DEFAULT_MULT, &[]);

/// Every def of this lane, for `thoughts::KNOWN`.
pub const DEFS: [&ThoughtDef; 21] = [
    &COLONIST_DIED, &WITNESSED_ALLY_DEATH, &WITNESSED_OUTSIDER_DEATH, &WITNESSED_FAMILY_DEATH, &MY_FRIEND_DIED, &MY_RIVAL_DIED,
    &MY_LOVER_DIED, &MY_FAMILY_DIED,
    &TRAVELER_DIED, &COLONIST_LOST, &RESCUED, &MY_FRIEND_LOST, &MY_RIVAL_LOST, &COLONIST_BANISHED,
    &ORGAN_HARVESTED_COLONY, &ORGAN_HARVESTED_MINE, &ENJOYED_OPERATION, &HELD_OFF_RAID, &RAIDERS_BROKE_US,
    &RAID_PAID_OFF, &RAID_FAILED,
];

/// Blocks within which a colonist sees an ally die (line of sight is not checked).
pub const WITNESS_RADIUS: f64 = 24.0;
/// Goodwill an organ taken without cause costs the prisoner's faction (Factions page).
pub const HARVEST_ANGER: f32 = -20.0;

fn near(a: Pos, b: Pos) -> bool {
    let d = [(a[0] - b[0]) as f64, (a[1] - b[1]) as f64, (a[2] - b[2]) as f64];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= WITNESS_RADIUS * WITNESS_RADIUS
}

impl Camp {
    /// Colonist `i`'s thought `def` (a trait may nullify it).
    fn give(&mut self, id: ColonistId, def: &ThoughtDef, now: u64) {
        self.give_raw(id, def, def.raw, None, now);
    }

    pub(crate) fn give_raw(&mut self, id: ColonistId, def: &ThoughtDef, raw: i32, source: Option<u32>, now: u64) {
        if let Some(i) = self.index(id) {
            let traits = self.colonists[i].traits.clone();
            self.colonists[i].thoughts.add_def(def, raw, now, &traits, source);
        }
    }

    /// Everyone in the camp (no prisoner, not `except`) gets `def`.
    fn give_all(&mut self, def: &ThoughtDef, except: Option<ColonistId>, now: u64) {
        let ids: Vec<ColonistId> = self.colonists.iter().filter(|c| c.prisoner.is_none() && Some(c.id) != except).map(|c| c.id).collect();
        for id in ids {
            self.give(id, def, now);
        }
    }

    /// Where each colonist last was (refreshed every social pass and at each kill), for witnesses.
    pub(crate) fn note_positions(&mut self, w: &dyn super::World) {
        for c in &self.colonists {
            if let Some(p) = w.colonist_pos(c.id) {
                self.rt.last_pos.insert(c.id, [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]);
            }
        }
    }

    /// Where each colonist's entity stands now (`locate` by entity UUID), read as someone dies: a death by
    /// command or blade can come before any social pass has noted a position.
    pub fn see_colonists(&mut self, locate: impl Fn(u128) -> Option<super::Vec3>) {
        for c in &self.colonists {
            if let Some(p) = locate(c.uuid) {
                self.rt.last_pos.insert(c.id, [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]);
            }
        }
    }

    /// The colonist `dead` died at `at`: the camp mourns, those near witness, lovers/family/friends
    /// grieve and rivals rejoice. Call it before the colonist leaves the roster; prisoners mourn nobody.
    pub fn on_colonist_died(&mut self, dead: ColonistId, at: Pos, now: u64) {
        if self.index(dead).is_some_and(|i| self.colonists[i].prisoner.is_some()) {
            return;
        }
        self.apply_death_mourning(dead, Some(at), now);
        self.rt.last_pos.remove(&dead);
    }

    /// Mourning for a colonist's death (`witness_at` is `None` for confirmed captivity deaths).
    /// Lover and family ties replace friend/rival thoughts; a nearby relative witnesses a family
    /// death instead of an ally death (`KIDNAP.md` 4.3).
    pub(crate) fn apply_death_mourning(&mut self, dead: ColonistId, witness_at: Option<Pos>, now: u64) {
        let mood_lover = self.rt.rules.mood_my_lover_died;
        let mood_family = self.rt.rules.mood_my_family_died;
        let dead_name = self.index(dead).map(|i| self.colonists[i].name.clone())
            .or_else(|| self.kidnapped.iter().find(|r| r.info.record_id == dead.0).map(|r| r.colonist.name.clone()));
        let observers: Vec<(ColonistId, i32, Option<super::kinship::Relation>, Option<Pos>)> = self
            .colonists
            .iter()
            .filter(|c| c.id != dead && c.prisoner.is_none())
            .map(|c| {
                (
                    c.id,
                    c.bonds.colonists.get(&dead.0).copied().unwrap_or(0),
                    super::kinship::relation(&self.kin, c.id, dead),
                    self.rt.last_pos.get(&c.id).copied(),
                )
            })
            .collect();
        for (id, score, rel, pos) in observers {
            // Named after the dead, so that their funeral can ease it.
            let about = Some(dead.0);
            self.give_raw(id, &COLONIST_DIED, COLONIST_DIED.raw, about, now);
            if let (Some(at), Some(p)) = (witness_at, pos) {
                if near(p, at) {
                    if matches!(rel, Some(super::kinship::Relation::Parent | super::kinship::Relation::Child | super::kinship::Relation::Sibling)) {
                        self.give_raw(id, &WITNESSED_FAMILY_DEATH, WITNESSED_FAMILY_DEATH.raw, about, now);
                    } else {
                        self.give_raw(id, &WITNESSED_ALLY_DEATH, WITNESSED_ALLY_DEATH.raw, about, now);
                    }
                }
            }
            match rel {
                Some(super::kinship::Relation::Lover) => self.give_raw(id, &MY_LOVER_DIED, mood_lover, Some(dead.0), now),
                Some(super::kinship::Relation::Parent | super::kinship::Relation::Child | super::kinship::Relation::Sibling) => {
                    self.give_raw(id, &MY_FAMILY_DIED, mood_family, Some(dead.0), now);
                }
                None => match people::standing(score) {
                    people::Standing::Friend | people::Standing::Friendly => {
                        self.give_raw(id, &MY_FRIEND_DIED, MY_FRIEND_DIED.raw, about, now);
                        if let Some(name) = &dead_name {
                            self.note_friend_lost(id, dead, name, now);
                        }
                    }
                    people::Standing::Rival => self.give(id, &MY_RIVAL_DIED, now),
                    _ => {}
                },
            }
        }
    }

    /// A guest died in the camp's care (`at` where, when known): "Traveler died" for everyone,
    /// "Witnessed outsider death" for those near.
    pub fn on_guest_died(&mut self, at: Option<Pos>, now: u64) {
        let seen: Vec<(ColonistId, bool)> =
            self.colonists.iter().filter(|c| c.prisoner.is_none()).map(|c| (c.id, at.zip(self.rt.last_pos.get(&c.id)).is_some_and(|(a, p)| near(*p, a)))).collect();
        for (id, witness) in seen {
            self.give(id, &TRAVELER_DIED, now);
            if witness {
                self.give(id, &WITNESSED_OUTSIDER_DEATH, now);
            }
        }
    }

    /// A guest or the lead trader died at `at`: the camp notes it (`guest_lost`) and, for a guest, mourns
    /// it as a traveler. True when it was one of theirs.
    pub fn guest_died(&mut self, uuid: u128, at: Option<Pos>, now: u64) -> bool {
        // The traveller waiting to be welcomed is a guest too.
        if let Some(v) = self.visitor.take_if(|v| v.uuid == uuid) {
            self.last_visit = now;
            self.rt.jail.notes.push(line!("message.foundry_settlements.guest_killed", "%s was killed.", &v.name));
            self.on_guest_died(at, now);
            let look = super::corpses::appearance_of_guest(&v.name, uuid);
            let body = self.add_corpse(v.name, super::corpses::Origin::Guest, true, None, at.unwrap_or(self.center), now);
            self.set_corpse_look(body, look);
            return true;
        }
        let guest = self.trade.guests.iter().find(|g| g.uuid == uuid).map(|g| g.name.clone());
        if !self.guest_lost(uuid) {
            return false;
        }
        if let Some(name) = guest {
            self.on_guest_died(at, now);
            let look = super::corpses::appearance_of_guest(&name, uuid);
            let body = self.add_corpse(name, super::corpses::Origin::Guest, true, None, at.unwrap_or(self.center), now);
            self.set_corpse_look(body, look);
        }
        true
    }

    /// A colonist is gone for good (kidnapped past the rescue window): the camp mourns them lost.
    pub fn on_colonist_lost(&mut self, lost: ColonistId, name: &str, now: u64) {
        let scores: Vec<(ColonistId, i32)> = self.colonists.iter().filter(|c| c.id != lost && c.prisoner.is_none()).map(|c| (c.id, c.bonds.colonists.get(&lost.0).copied().unwrap_or(0))).collect();
        for (id, score) in scores {
            self.give(id, &COLONIST_LOST, now);
            match people::standing(score) {
                people::Standing::Friend | people::Standing::Friendly => {
                    self.give(id, &MY_FRIEND_LOST, now);
                    self.note_friend_lost(id, lost, name, now);
                }
                people::Standing::Rival => self.give(id, &MY_RIVAL_LOST, now),
                _ => {}
            }
        }
    }

    /// A colonist who was taken is brought back.
    pub fn on_colonist_rescued(&mut self, id: ColonistId, now: u64) {
        self.on_colonist_rescued_by(id, Rescuer::Unknown, now);
    }

    pub fn on_colonist_rescued_by(&mut self, id: ColonistId, by: Rescuer, now: u64) {
        self.give(id, &RESCUED, now);
        self.note_rescue(id, by, now);
    }

    pub fn on_raid_held_off(&mut self, now: u64) {
        self.give_all(&HELD_OFF_RAID, None, now);
    }

    pub fn on_raiders_broke_us(&mut self, now: u64) {
        self.give_all(&RAIDERS_BROKE_US, None, now);
    }

    pub fn on_own_raid_ended(&mut self, took: bool, now: u64) {
        self.give_all(if took { &RAID_PAID_OFF } else { &RAID_FAILED }, None, now);
    }

    /// A colonist was banished (B-8): everyone left gets "Colonist banished". The banished is
    /// already off the roster when this runs.
    pub fn on_colonist_banished(&mut self, now: u64) {
        self.give_all(&COLONIST_BANISHED, None, now);
    }

    /// Orders `id` banished (a prisoner is released through the prison, not banished). True when queued.
    pub fn banish(&mut self, id: ColonistId) -> bool {
        if self.index(id).is_none_or(|i| self.colonists[i].prisoner.is_some()) || self.rt.banished.contains(&id) {
            return false;
        }
        if self.held_by_caravan(id) {
            return false;
        }
        self.rt.banished.push(id);
        true
    }

    /// Whether `id` is out of the world with a caravan, so it can't leave the roster; says so in the camp.
    pub(crate) fn held_by_caravan(&mut self, id: ColonistId) -> bool {
        let Some(i) = self.index(id).filter(|&i| self.colonist_away_on_caravan(i)) else { return false };
        let name = self.colonists[i].name.clone();
        self.rt.jail.notes.push(crate::line!("message.foundry_settlements.colonist_on_caravan", "%s is with a caravan.", name));
        true
    }

    /// Each tick: the banished leave the camp (the body is dismissed), the rest are shaken.
    pub(crate) fn banish_pass(&mut self, w: &mut dyn super::World, now: u64) {
        for id in std::mem::take(&mut self.rt.banished) {
            // It may have left with a caravan since the order.
            if self.held_by_caravan(id) {
                continue;
            }
            let Some(i) = self.index(id) else { continue };
            let name = self.colonists[i].name.clone();
            self.leave_goods(i, w);
            w.dismiss(id);
            self.remove(id);
            self.rt.last_pos.remove(&id);
            self.on_colonist_banished(now);
            for o in self.colonists.iter_mut() {
                o.bonds.colonists.remove(&id.0);
            }
            self.rt.jail.notes.push(crate::line!("message.foundry_settlements.banished", "%s was banished from the camp.", name));
        }
    }

    /// The one entry point of theme C's explicit Operations bill after a successful organ harvest:
    /// the colony thought for all, the victim's thought, the doctor's and (a prisoner of a
    /// non-hostile faction) the faction's anger.
    pub fn note_harvest(&mut self, victim: Option<ColonistId>, prisoner: bool, faction: Option<u8>, doctor: ColonistId, now: u64) {
        self.give_all(&ORGAN_HARVESTED_COLONY, None, now);
        if let Some(v) = victim {
            self.give(v, &ORGAN_HARVESTED_MINE, now);
        }
        if self.index(doctor).is_some_and(|i| self.colonists[i].has(Trait::Bloodlust)) {
            self.give(doctor, &ENJOYED_OPERATION, now);
        }
        if let (true, Some(f)) = (prisoner, faction) {
            if self.factions.get(f).is_some_and(|f| f.status != super::factions::Status::Hostile) {
                self.factions.change_goodwill(f, HARVEST_ANGER, super::factions::Why::Organs, now);
            }
        }
    }
}
