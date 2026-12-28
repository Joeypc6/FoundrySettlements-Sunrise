//! Trained animal runtime behaviours: guard, release, rescue and haul (spec 5.8, 9.2). H6.

use super::allegiance::{Snapshot, side_of};
use crate::core::animals::allegiance::{Side, Stance, relation};
use crate::core::animals::big_beds;
use crate::core::animals::butcher::CARRY_Y_OFFSET;
use crate::core::animals::rescue::{BedSize, free_bed};
use crate::core::animals::tame::revenge_damage;
use crate::core::animals::trained::{
    self as core, CombatMemory, CombatStep, GUARD_RANGE, HAUL_SEEK_RANGE, HaulPhase, HaulStep, RELEASE_RANGE, RESCUE_SEEK_RANGE, RescuePatient,
    RescuePhase, RescueStep, STEP_TICKS, TargetCandidate,
};
use crate::core::animals::{AnimalData, FEEDING_SPOT, MasterRef, Owner, Settings, handle_of};
use crate::core::camp::{Camp, TaskKind};
use crate::core::claims::Claim;
use crate::core::jobs::JobKey;
use crate::core::{ColonistId, Pos};
use crate::core::mobs::pack::owed_before_peaceful;
use crate::engine::mobs::pack::drop_pack;
use crate::engine::state::State;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

const HAULING_TAG: &str = "foundry.hauling";

#[derive(Clone, Copy)]
struct CombatJob {
    target: u32,
    last_strike: u64,
}

#[derive(Clone, Copy)]
struct RescueJob {
    colony_id: u32,
    patient: RescuePatient,
    patient_entity: u32,
    bed: Pos,
    phase: RescuePhase,
    started: u64,
}

#[derive(Clone, Copy)]
struct HaulJob {
    colony_id: u32,
    item_entity: u32,
    stockpile: Pos,
    phase: HaulPhase,
    started: u64,
}

#[derive(Default)]
struct Runtime {
    memory: CombatMemory,
    combat: HashMap<u32, CombatJob>,
    rescue: HashMap<u32, RescueJob>,
    haul: HashMap<u32, HaulJob>,
}

static RUNTIME: Mutex<Option<Runtime>> = Mutex::new(None);

fn with_rt<R>(f: impl FnOnce(&mut Runtime) -> R) -> R {
    let mut guard = RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Runtime::default))
}

pub(crate) fn is_busy(entity_id: u32) -> bool {
    with_rt(|rt| rt.combat.contains_key(&entity_id) || rt.rescue.contains_key(&entity_id) || rt.haul.contains_key(&entity_id))
}

pub(super) fn ordered(animal: u32) -> Option<u32> {
    with_rt(|rt| rt.combat.get(&animal).map(|j| j.target))
}

pub(super) fn hauling(animal: u32) -> bool {
    with_rt(|rt| rt.haul.contains_key(&animal))
}

pub(crate) fn hurt_by(victim: u32, now: u64) -> Option<u32> {
    with_rt(|rt| rt.memory.recent_attacker(victim, now))
}

pub fn damaged(_level: &mut dyn HitHost, event: &mut LivingDamagePostEvent<'_>) {
    if event.entity <= 0 || event.source.causing <= 0 || event.entity == event.source.causing {
        return;
    }
    if event.container.new_damage() <= 0.0 {
        return;
    }
    let melee = core::is_melee_damage(event.source.causing, event.source.direct, event.source.damage_type);
    remember_hit(event.entity as u32, event.source.causing as u32, melee);
}

fn remember_hit(victim: u32, attacker: u32, melee: bool) {
    let now = crate::engine::damage::now();
    with_rt(|rt| rt.memory.record_hit(victim, attacker, melee, now));
}

pub(super) fn stand_down(animal: u32) {
    with_rt(|rt| rt.combat.remove(&animal));
}

pub fn left(entity: u32) {
    with_rt(|rt| {
        rt.memory.forget(entity);
        rt.combat.remove(&entity);
        rt.rescue.remove(&entity);
        rt.haul.remove(&entity);
    });
}

pub fn reset() {
    *RUNTIME.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn interact(_host: &mut HostSide<'_>, _event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    None
}

fn camp_by_colony(camps: &[Camp], colony_id: u32) -> Option<&Camp> {
    camps.iter().find(|c| c.colony_id == colony_id)
}

fn camp_by_colony_mut(camps: &mut [Camp], colony_id: u32) -> Option<&mut Camp> {
    camps.iter_mut().find(|c| c.colony_id == colony_id)
}

fn resolve_master(host: &dyn ServerHost, level: LevelRef, state: &State, data: &AnimalData) -> Option<EntityRef> {
    match data.master {
        Some(MasterRef::Player(uuid)) => host.player(uuid).filter(|p| p.level(host) == Some(level)).and_then(|p| p.body(host)).map(|body| body.entity()),
        Some(MasterRef::Colonist(cid)) => state
            .camps
            .iter()
            .flat_map(|c| c.colonists.iter())
            .find(|c| c.id.0 == cid)
            .and_then(|c| level.entity_by_uuid(host, EntityUuid(c.uuid))),
        None => match data.owner {
            Some(Owner::Player(uuid)) => host.player(uuid).filter(|p| p.level(host) == Some(level)).and_then(|p| p.body(host)).map(|body| body.entity()),
            _ => None,
        },
    }
}

fn build_candidate(
    host: &mut dyn ServerHost,
    snap: &Snapshot,
    owner: Owner,
    anchor: [f64; 3],
    entity: EntityRef,
    threat_handles: &[u64],
) -> Option<TargetCandidate> {
    if entity.is_alive(&*host) != Some(true) {
        return None;
    }
    let pos = entity.position(&*host)?;
    let flags = super::table::get(entity.id().get());
    let side = side_of(&*host, snap, Side::from(owner), entity);
    if let Side::Player(uuid) = side {
        let out_of_play = |p: PlayerRef| p.is_creative(&*host) == Some(true) || p.is_spectator(&*host) == Some(true);
        if host.player(uuid).is_some_and(out_of_play) {
            return None;
        }
    }
    let stance = relation(&snap.relations, Side::from(owner), side);
    let is_ally = stance == Stance::Ally;
    let in_threats = entity.uuid(host).is_some_and(|u| threat_handles.contains(&handle_of(u)));
    let is_hostile = !is_ally && (in_threats || stance == Stance::Hostile);
    Some(TargetCandidate {
        entity_id: entity.id().get(),
        dist_sq_from_anchor: core::dist_sq_3(anchor, pos),
        is_hostile,
        is_ally,
        downed_or_corpse: flags.downed || flags.corpse,
    })
}

fn clear_combat_target(host: &mut dyn ServerHost, animal: EntityRef) {
    if let Some(mob) = host.mob(animal) {
        let _ = mob.set_target(host, None);
        let _ = mob.set_brain_target(host, None);
        let _ = mob.set_aggressive(host, false);
    }
}

fn find_guard_defend_target(host: &mut dyn ServerHost, level: LevelRef, state: &State, master: MasterRef, anchor: [f64; 3]) -> Option<EntityRef> {
    let MasterRef::Colonist(cid) = master else { return None };
    let target_handle = state
        .camps
        .iter()
        .flat_map(|c| c.colonists.iter())
        .find(|c| c.id.0 == cid)
        .and_then(|c| match c.task.as_ref().map(|t| &t.kind) {
            Some(TaskKind::Job(JobKey::Defend { target })) => Some(*target),
            _ => None,
        })?;
    let r = RELEASE_RANGE;
    let min = [anchor[0] - r, anchor[1] - 8.0, anchor[2] - r];
    let max = [anchor[0] + r, anchor[1] + 8.0, anchor[2] + r];
    let mut nearby = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        if host.living(e).is_some() {
            nearby.push(e);
        }
        std::ops::ControlFlow::Continue(())
    });
    nearby.into_iter().find(|&e| e.uuid(host).is_some_and(|u| handle_of(u) == target_handle))
}

fn tick_combat(
    host: &mut dyn ServerHost,
    level: LevelRef,
    state: &State,
    snap: &Snapshot,
    animal: EntityRef,
    data: &AnimalData,
    guards_inherent: bool,
    now: u64,
) -> bool {
    let Some(owner) = data.owner else { return false };
    let can_guard = core::can_guard(data, guards_inherent);
    let can_release = core::can_release(data);
    if !can_guard && !can_release {
        let had = with_rt(|rt| rt.combat.remove(&animal.id().get()).is_some());
        if had {
            clear_combat_target(host, animal);
        }
        return false;
    }

    let Some(animal_pos) = animal.position(&*host) else { return false };
    let master_entity = resolve_master(&*host, level, state, data);
    let anchor = master_entity.and_then(|m| m.position(&*host)).unwrap_or(animal_pos);

    let threat_handles: Vec<u64> = match owner {
        Owner::Colony(cid) => camp_by_colony(&state.camps, cid)
            .map(|c| c.rt.threats.iter().map(|t| t.handle).collect())
            .unwrap_or_default(),
        Owner::Player(_) => Vec::new(),
    };

    let current = with_rt(|rt| rt.combat.get(&animal.id().get()).copied());

    // Re-evaluate Release target even while fighting so master focus switches promptly.
    let release_entity = if can_release {
        data.master
            .and_then(|m| find_guard_defend_target(host, level, state, m, anchor))
            .or_else(|| {
                let mid = master_entity?.id().get();
                let tid = with_rt(|rt| rt.memory.recent_melee_target(mid, now))?;
                host.entity(tid)
            })
    } else {
        None
    };

    let release_cand = release_entity.and_then(|e| build_candidate(host, snap, owner, anchor, e, &threat_handles));

    let chosen_target = if let Some(rel_id) = core::pick_combat_target(animal.id().get(), release_cand, &[], &[]) {
        Some(rel_id)
    } else if let Some(job) = current {
        let valid = host
            .entity(job.target)
            .and_then(|e| build_candidate(host, snap, owner, anchor, e, &threat_handles))
            .is_some_and(|c| !c.is_ally && !c.downed_or_corpse && c.dist_sq_from_anchor <= core::COMBAT_LEASH_RANGE.powi(2));
        if valid { Some(job.target) } else { None }
    } else if can_guard {
        let mut retaliation = Vec::new();
        if let Some(mid) = master_entity.map(|m| m.id().get()) {
            if let Some(att_id) = with_rt(|rt| rt.memory.recent_attacker(mid, now)) {
                if let Some(att) = host.entity(att_id) {
                    if let Some(c) = build_candidate(host, snap, owner, anchor, att, &threat_handles) {
                        retaliation.push(c);
                    }
                }
            }
        }
        if let Some(att_id) = with_rt(|rt| rt.memory.recent_attacker(animal.id().get(), now)) {
            if let Some(att) = host.entity(att_id) {
                if let Some(c) = build_candidate(host, snap, owner, anchor, att, &threat_handles) {
                    retaliation.push(c);
                }
            }
        }
        let mut raw_nearby = Vec::new();
        let r = GUARD_RANGE;
        let min = [anchor[0] - r, anchor[1] - 8.0, anchor[2] - r];
        let max = [anchor[0] + r, anchor[1] + 8.0, anchor[2] + r];
        let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
            if e.id().get() != animal.id().get() && host.living(e).is_some() {
                raw_nearby.push(e);
            }
            std::ops::ControlFlow::Continue(())
        });
        let mut nearby = Vec::new();
        for e in raw_nearby {
            if let Some(c) = build_candidate(host, snap, owner, anchor, e, &threat_handles) {
                if c.is_hostile {
                    nearby.push(c);
                }
            }
        }
        core::pick_combat_target(animal.id().get(), None, &retaliation, &nearby)
    } else {
        None
    };

    let Some(target_id) = chosen_target else {
        if current.is_some() {
            with_rt(|rt| rt.combat.remove(&animal.id().get()));
            clear_combat_target(host, animal);
        }
        return false;
    };

    let Some(target) = host.entity(target_id) else {
        with_rt(|rt| rt.combat.remove(&animal.id().get()));
        clear_combat_target(host, animal);
        return false;
    };
    let Some(tp) = target.position(&*host) else {
        with_rt(|rt| rt.combat.remove(&animal.id().get()));
        clear_combat_target(host, animal);
        return false;
    };

    let mut job = current.filter(|j| j.target == target_id).unwrap_or(CombatJob { target: target_id, last_strike: 0 });
    let d2_anchor = core::dist_sq_3(anchor, tp);
    let d2_self = core::dist_sq_3(animal_pos, tp);
    let in_reach = host.living(animal).and_then(|l| l.in_melee_range(&*host, target)).unwrap_or(d2_self <= 6.25);

    // Recorded before `set_target`, whose target filter must see the order.
    with_rt(|rt| rt.combat.insert(animal.id().get(), job));

    match core::combat_step(now, job.last_strike, d2_anchor, in_reach, target.is_alive(&*host) != Some(true)) {
        CombatStep::End => {
            with_rt(|rt| rt.combat.remove(&animal.id().get()));
            clear_combat_target(host, animal);
            false
        }
        CombatStep::Chase => {
            if let Some(mob) = host.mob(animal) {
                if let Some(lt) = host.living(target) {
                    let _ = mob.set_target(host, Some(lt)) || mob.set_brain_target(host, Some(lt));
                }
                let _ = mob.set_aggressive(host, true);
                let _ = mob.clear_restriction(host);
                let _ = mob.move_to(host, tp, 1.25);
            }
            with_rt(|rt| rt.combat.insert(animal.id().get(), job));
            true
        }
        CombatStep::Strike => {
            if let Some(mob) = host.mob(animal) {
                let _ = mob.look_at(host, tp);
                let _ = mob.move_to(host, tp, 1.25);
                if let Some(lt) = host.living(target) {
                    let _ = mob.set_target(host, Some(lt)) || mob.set_brain_target(host, Some(lt));
                }
                let _ = mob.set_aggressive(host, true);
            }
            let atk = host.living(animal).and_then(|l| l.attribute_value(&*host, "minecraft:attack_damage"));
            let dmg = revenge_damage(atk);
            let _ = target.hurt(host, "minecraft:mob_attack", dmg, Some(animal), Some(animal));
            job.last_strike = now;
            with_rt(|rt| rt.combat.insert(animal.id().get(), job));
            true
        }
    }
}

fn set_down_carried(host: &mut dyn ServerHost, patient_entity: EntityRef, at: [f64; 3]) {
    super::carry::set_no_gravity(host, patient_entity, false);
    let _ = patient_entity.teleport_to(host, at, None);
}

fn abort_rescue(host: &mut dyn ServerHost, animal_id: u32, job: RescueJob, fallback_pos: Option<[f64; 3]>) {
    with_rt(|rt| rt.rescue.remove(&animal_id));
    if job.phase == RescuePhase::Carrying {
        if let Some(patient) = host.entity(job.patient_entity) {
            let pos = fallback_pos.or_else(|| patient.position(&*host));
            if let Some(p) = pos {
                set_down_carried(host, patient, p);
            } else {
                super::carry::set_no_gravity(host, patient, false);
            }
        }
    }
}

fn carry_follow_rescues(host: &mut dyn ServerHost) {
    let carrying: Vec<(u32, RescueJob)> = with_rt(|rt| {
        rt.rescue
            .iter()
            .filter(|(_, j)| j.phase == RescuePhase::Carrying)
            .map(|(&id, &j)| (id, j))
            .collect()
    });
    for (animal_id, job) in carrying {
        let Some(animal) = host.entity(animal_id) else {
            abort_rescue(host, animal_id, job, None);
            continue;
        };
        let pos = animal.position(&*host);
        if animal.is_alive(&*host) != Some(true) {
            abort_rescue(host, animal_id, job, pos);
            continue;
        }
        let flags = super::table::get(animal_id);
        if !flags.tamed || flags.downed || flags.corpse {
            abort_rescue(host, animal_id, job, pos);
            continue;
        }
        let (Some(ap), Some(patient)) = (pos, host.entity(job.patient_entity)) else {
            abort_rescue(host, animal_id, job, pos);
            continue;
        };
        if patient.is_alive(&*host) != Some(true) {
            abort_rescue(host, animal_id, job, Some(ap));
            continue;
        }
        let _ = patient.teleport_to(host, [ap[0], ap[1] + CARRY_Y_OFFSET, ap[2]], None);
    }
}

fn patient_still_needs_rescue(host: &dyn Host, state: &State, job: &RescueJob) -> bool {
    let Some(patient) = host.entity(job.patient_entity) else { return false };
    if patient.is_alive(host) != Some(true) {
        return false;
    }
    match job.patient {
        RescuePatient::Colonist(cid) => camp_by_colony(&state.camps, job.colony_id).is_some_and(|camp| {
            camp.rt.downed.contains(&cid)
                && !camp.rt.carrying.iter().any(|&(p, _)| p == cid)
                && camp
                    .colonists
                    .iter()
                    .find(|c| c.id == cid)
                    .is_some_and(|c| !c.asleep && !matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Sleep)))
        }),
        RescuePatient::Animal(eid) => {
            let f = super::table::get(eid);
            f.downed && f.tamed && !f.corpse
        }
    }
}

fn start_rescue(host: &dyn ServerHost, level: LevelRef, state: &State, animal_id: u32, animal_pos: [f64; 3], colony_id: u32, now: u64) -> Option<RescueJob> {
    let camp = camp_by_colony(&state.camps, colony_id)?;
    let claimed_patients: Vec<RescuePatient> = with_rt(|rt| rt.rescue.values().map(|j| j.patient).collect());
    let claimed_beds: Vec<Pos> = with_rt(|rt| rt.rescue.values().map(|j| j.bed).collect());

    // 1. Prefer downed colonists of the colony.
    let mut occupied_beds: Vec<Pos> = camp
        .colonists
        .iter()
        .filter_map(|c| c.sickbed.or_else(|| if c.asleep { crate::core::bed_convert::sleep_bed(c).or(c.bed) } else { None }))
        .collect();
    occupied_beds.extend(claimed_beds.iter().copied());
    occupied_beds.extend(camp.lain_beds());
    let hospital_beds = camp.hospital_beds();

    let mut best_colonist: Option<(f64, ColonistId, u32, Pos)> = None;
    for &cid in &camp.rt.downed {
        if claimed_patients.contains(&RescuePatient::Colonist(cid)) || camp.rt.carrying.iter().any(|&(p, _)| p == cid) {
            continue;
        }
        let Some(c) = camp.colonists.iter().find(|c| c.id == cid) else { continue };
        if c.asleep || matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Sleep)) {
            continue;
        }
        let Some(pe) = level.entity_by_uuid(host, EntityUuid(c.uuid)) else { continue };
        let Some(pp) = pe.position(host) else { continue };
        let d2 = core::dist_sq_3(animal_pos, pp);
        if d2 > RESCUE_SEEK_RANGE * RESCUE_SEEK_RANGE {
            continue;
        }
        let Some(bed) = core::pick_colonist_bed(pp, c.bed, &hospital_beds, &camp.rt.beds, &occupied_beds) else {
            continue;
        };
        if best_colonist.is_none_or(|(bd, _, _, _)| d2 < bd) {
            best_colonist = Some((d2, cid, pe.id().get(), bed));
        }
    }
    if let Some((_, cid, pe_id, bed)) = best_colonist {
        return Some(RescueJob {
            colony_id,
            patient: RescuePatient::Colonist(cid),
            patient_entity: pe_id,
            bed,
            phase: RescuePhase::Approaching,
            started: now,
        });
    }

    // 2. Otherwise rescue a downed tamed animal of the colony onto a free animal bed.
    if crate::core::animals::rescue::rest_places(camp).next().is_none() {
        return None;
    }
    let mut occupied_animal_beds = claimed_beds;
    let mut best_animal: Option<(f64, u32, Pos)> = None;
    for row in &camp.herd {
        let Some(ae) = level.entity_by_uuid(host, EntityUuid(row.uuid)) else { continue };
        let ae_id = ae.id().get();
        if ae_id == animal_id || ae.is_alive(host) != Some(true) {
            continue;
        }
        let f = super::table::get(ae_id);
        if !f.downed || !f.tamed || f.corpse {
            continue;
        }
        let Some(ap) = ae.position(host) else { continue };
        let bp = [ap[0].floor() as i32, ap[1].floor() as i32, ap[2].floor() as i32];
        if crate::core::animals::rescue::rest_places(camp).any(|p| big_beds::lies_on(camp, ap, p)) {
            occupied_animal_beds.push(bp);
            continue;
        }
        if claimed_patients.contains(&RescuePatient::Animal(ae_id)) {
            continue;
        }
        let d2 = core::dist_sq_3(animal_pos, ap);
        if d2 > RESCUE_SEEK_RANGE * RESCUE_SEEK_RANGE {
            continue;
        }
        let handle = handle_of(row.uuid);
        let fit = ae.dimensions(host).map_or(BedSize::Small, |[w, h]| BedSize::for_hitbox(w as f32, h as f32));
        let Some(bed) = free_bed(camp, bp, fit, Some(handle), &occupied_animal_beds) else { continue };
        if best_animal.is_none_or(|(bd, _, _)| d2 < bd) {
            best_animal = Some((d2, ae_id, bed));
        }
    }
    best_animal.map(|(_, ae_id, bed)| RescueJob {
        colony_id,
        patient: RescuePatient::Animal(ae_id),
        patient_entity: ae_id,
        bed,
        phase: RescuePhase::Approaching,
        started: now,
    })
}

/// The middle of the job's bed, `height` over its floor.
fn bed_point(state: &State, job: &RescueJob, height: f64) -> [f64; 3] {
    let cells = camp_by_colony(&state.camps, job.colony_id).map_or_else(|| vec![job.bed], |camp| big_beds::cells_of(camp, job.bed));
    big_beds::middle(&cells, height)
}

fn tick_rescue(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, animal: EntityRef, data: &AnimalData, now: u64) -> bool {
    let existing = with_rt(|rt| rt.rescue.get(&animal.id().get()).copied());
    if !core::can_rescue(data) {
        if let Some(job) = existing {
            let pos = animal.position(&*host);
            abort_rescue(host, animal.id().get(), job, pos);
        }
        return false;
    }
    let Some(Owner::Colony(colony_id)) = data.owner else { return false };
    let Some(ap) = animal.position(&*host) else { return false };

    let mut job = match existing {
        Some(j) => j,
        None => match start_rescue(&*host, level, state, animal.id().get(), ap, colony_id, now) {
            Some(j) => {
                with_rt(|rt| rt.rescue.insert(animal.id().get(), j));
                j
            }
            None => return false,
        },
    };

    let valid = patient_still_needs_rescue(&*host, state, &job);
    let target_d2 = match job.phase {
        RescuePhase::Approaching => host
            .entity(job.patient_entity)
            .and_then(|e| e.position(&*host))
            .map(|p| core::dist_sq_3(ap, p))
            .unwrap_or(f64::MAX),
        RescuePhase::Carrying => core::dist_sq_3(ap, bed_point(state, &job, 0.0)),
    };

    match core::rescue_step(job.phase, now, job.started, target_d2, valid) {
        RescueStep::Abort => {
            abort_rescue(host, animal.id().get(), job, Some(ap));
            false
        }
        RescueStep::MoveToPatient => {
            if let (Some(mob), Some(pp)) = (host.mob(animal), host.entity(job.patient_entity).and_then(|e| e.position(&*host))) {
                let _ = mob.clear_restriction(host);
                let _ = mob.move_to(host, pp, 1.1);
            }
            true
        }
        RescueStep::PickUp => {
            if let Some(patient) = host.entity(job.patient_entity) {
                super::carry::set_no_gravity(host, patient, true);
                let _ = patient.detach_leash(host, true);
                let _ = patient.stop_riding(host);
                let _ = patient.teleport_to(host, [ap[0], ap[1] + CARRY_Y_OFFSET, ap[2]], None);
                job.phase = RescuePhase::Carrying;
                job.started = now;
                with_rt(|rt| rt.rescue.insert(animal.id().get(), job));
                true
            } else {
                abort_rescue(host, animal.id().get(), job, Some(ap));
                false
            }
        }
        RescueStep::CarryToBed => {
            if let Some(mob) = host.mob(animal) {
                let bed_pt = bed_point(state, &job, 0.0);
                let _ = mob.clear_restriction(host);
                let _ = mob.move_to(host, bed_pt, 0.9);
            }
            true
        }
        RescueStep::LayDown => {
            with_rt(|rt| rt.rescue.remove(&animal.id().get()));
            let bed_pt = bed_point(state, &job, 0.25);
            if let Some(patient) = host.entity(job.patient_entity) {
                set_down_carried(host, patient, bed_pt);
            }
            if let RescuePatient::Colonist(cid) = job.patient {
                if let Some(camp) = camp_by_colony_mut(&mut state.camps, job.colony_id) {
                    if let Some(ci) = camp.colonists.iter().position(|c| c.id == cid) {
                        camp.settle_in_bed(ci, job.bed, now);
                        camp.on_colonist_rescued_by(cid, crate::core::journal::Rescuer::Animal, now);
                        state.dirty = true;
                    }
                }
            }
            false
        }
    }
}

fn drop_main_hand(host: &mut dyn ServerHost, level: LevelRef, animal: EntityRef) {
    let Some(living) = host.living(animal) else { return };
    let held = living.with_equipment(&*host, EquipmentSlot::MainHand, |v| v.project()).flatten();
    if let Some(stack) = held {
        let _ = living.set_equipment(host, EquipmentSlot::MainHand, None);
        if let Some(pos) = animal.position(&*host) {
            let _ = level.spawn_item(host, pos[0], pos[1] + 0.3, pos[2], stack, 10);
        }
    }
}

fn abort_haul(host: &mut dyn ServerHost, level: LevelRef, animal: EntityRef, job: HaulJob) {
    with_rt(|rt| rt.haul.remove(&animal.id().get()));
    let _ = animal.remove_tag(host, HAULING_TAG);
    if job.phase == HaulPhase::Delivering {
        drop_main_hand(host, level, animal);
    }
}

fn deposit_stack(host: &mut dyn ServerHost, level: LevelRef, stockpiles: &[Pos], primary: Pos, mut stack: ItemStack) -> Option<ItemStack> {
    let mut order = Vec::with_capacity(stockpiles.len() + 1);
    order.push(primary);
    for &p in stockpiles {
        if p != primary {
            order.push(p);
        }
    }
    for pos in order {
        let Some(cap) = level.capability(host, &ITEMS, pos, None) else { continue };
        let res = ItemResource::of(&stack);
        let want = stack.count();
        let got = host.transaction(|h, tx| cap.insert(h, tx, &res, want).map_err(|_| ())).unwrap_or(0);
        if got >= want {
            return None;
        }
        if got > 0 {
            let _ = stack.set_count(want - got);
        }
    }
    Some(stack)
}

#[allow(clippy::too_many_arguments)]
fn start_haul(host: &dyn Host, level: LevelRef, state: &State, uuid: Option<u128>, animal_pos: [f64; 3], colony_id: u32, in_claim_only: bool, now: u64) -> Option<HaulJob> {
    let camp = camp_by_colony(&state.camps, colony_id)?;
    let area = uuid.and_then(|u| crate::core::animals::pens::area_of(camp, u));
    let stockpiles: Vec<Pos> = camp.rt.stockpiles.iter().copied().filter(|p| area.is_none_or(|a| a.contains(*p))).collect();
    if stockpiles.is_empty() {
        return None;
    }
    let claimed: Vec<u32> = with_rt(|rt| rt.haul.values().filter(|j| j.phase == HaulPhase::Seeking).map(|j| j.item_entity).collect());
    let r = HAUL_SEEK_RANGE;
    let min = [animal_pos[0] - r, animal_pos[1] - 4.0, animal_pos[2] - r];
    let max = [animal_pos[0] + r, animal_pos[1] + 4.0, animal_pos[2] + r];
    let camp_lim = f64::from(camp.radius + 8);
    let claim = in_claim_only.then(|| Claim::of(camp));
    let mut best: Option<(f64, u32, [f64; 3])> = None;

    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        if claimed.contains(&e.id().get()) {
            return std::ops::ControlFlow::Continue(());
        }
        let Some(ie) = host.item_entity(e) else {
            return std::ops::ControlFlow::Continue(());
        };
        let Some(ip) = e.position(host) else {
            return std::ops::ControlFlow::Continue(());
        };
        if core::dist_sq_pos(ip, camp.center) > camp_lim * camp_lim {
            return std::ops::ControlFlow::Continue(());
        }
        let ib = [ip[0].floor() as i32, ip[1].floor() as i32, ip[2].floor() as i32];
        if claim.as_ref().is_some_and(|c| !c.holds(ib)) || area.is_some_and(|a| !a.contains(ib)) {
            return std::ops::ControlFlow::Continue(());
        }
        if level.block_state(host, ib).and_then(|s| s.block().id(host)) == Some(FEEDING_SPOT) {
            return std::ops::ControlFlow::Continue(());
        }
        let non_empty = ie.with_stack(host, |v| v.project().is_some_and(|s| s.count() > 0)).unwrap_or(false);
        if non_empty {
            let d2 = core::dist_sq_3(animal_pos, ip);
            if best.is_none_or(|(bd, _, _)| d2 < bd) {
                best = Some((d2, e.id().get(), ip));
            }
        }
        std::ops::ControlFlow::Continue(())
    });

    let (_, item_entity, ip) = best?;
    let stockpile = core::pick_stockpile(ip, &stockpiles)?;
    Some(HaulJob { colony_id, item_entity, stockpile, phase: HaulPhase::Seeking, started: now })
}

#[allow(clippy::too_many_arguments)]
fn tick_haul(host: &mut dyn ServerHost, level: LevelRef, state: &State, animal: EntityRef, data: &AnimalData, inherent: bool, now: u64) -> bool {
    let existing = with_rt(|rt| rt.haul.get(&animal.id().get()).copied());
    if !core::can_haul_as(data, inherent) {
        if let Some(job) = existing {
            abort_haul(host, level, animal, job);
        }
        return false;
    }
    let Some(Owner::Colony(colony_id)) = data.owner else { return false };
    let Some(ap) = animal.position(&*host) else { return false };

    let mut job = match existing {
        Some(j) => j,
        None => {
            // Do not start a new haul if main hand is already occupied.
            let holding = host
                .living(animal)
                .and_then(|l| l.with_equipment(&*host, EquipmentSlot::MainHand, |v| v.project().is_some()))
                .unwrap_or(false);
            if holding {
                // A haul cut off by a reload: the tag says the held stack is colony stock.
                if !animal.tags(&*host).is_some_and(|t| t.contains(HAULING_TAG)) {
                    return false;
                }
                let stockpile = camp_by_colony(&state.camps, colony_id).and_then(|c| core::pick_stockpile(ap, &c.rt.stockpiles));
                let Some(stockpile) = stockpile else { return false };
                let j = HaulJob { colony_id, item_entity: 0, stockpile, phase: HaulPhase::Delivering, started: now };
                with_rt(|rt| rt.haul.insert(animal.id().get(), j));
                j
            } else {
                let uuid = animal.uuid(host);
                match start_haul(&*host, level, state, uuid, ap, colony_id, inherent, now) {
                    Some(j) => {
                        with_rt(|rt| rt.haul.insert(animal.id().get(), j));
                        j
                    }
                    None => return false,
                }
            }
        }
    };

    let (valid, d2) = match job.phase {
        HaulPhase::Seeking => match host.entity(job.item_entity).filter(|e| e.is_alive(&*host) == Some(true)) {
            Some(e) => match e.position(&*host) {
                Some(ip) => (true, core::dist_sq_3(ap, ip)),
                None => (false, f64::MAX),
            },
            None => (false, f64::MAX),
        },
        HaulPhase::Delivering => {
            let holding = host
                .living(animal)
                .and_then(|l| l.with_equipment(&*host, EquipmentSlot::MainHand, |v| v.project().is_some()))
                .unwrap_or(false);
            (holding, core::dist_sq_pos(ap, job.stockpile))
        }
    };

    match core::haul_step(job.phase, now, job.started, d2, valid) {
        HaulStep::Abort => {
            abort_haul(host, level, animal, job);
            false
        }
        HaulStep::MoveToItem => {
            if let (Some(mob), Some(ip)) = (host.mob(animal), host.entity(job.item_entity).and_then(|e| e.position(&*host))) {
                let _ = mob.clear_restriction(host);
                let _ = mob.move_to(host, ip, 1.15);
            }
            true
        }
        HaulStep::PickUp => {
            let picked = host
                .entity(job.item_entity)
                .and_then(|e| host.item_entity(e).map(|ie| (e, ie)))
                .and_then(|(e, ie)| ie.with_stack(&*host, |v| v.project()).flatten().map(|s| (e, s)));
            let Some((item_e, stack)) = picked else {
                abort_haul(host, level, animal, job);
                return false;
            };
            let Some(living) = host.living(animal) else {
                abort_haul(host, level, animal, job);
                return false;
            };
            if living.set_equipment(host, EquipmentSlot::MainHand, Some(stack)).is_ok_and(|ok| ok) {
                let _ = item_e.discard(host);
                let _ = animal.add_tag(host, HAULING_TAG);
                job.phase = HaulPhase::Delivering;
                job.started = now;
                with_rt(|rt| rt.haul.insert(animal.id().get(), job));
                true
            } else {
                abort_haul(host, level, animal, job);
                false
            }
        }
        HaulStep::MoveToStockpile => {
            if let Some(mob) = host.mob(animal) {
                let sp = [f64::from(job.stockpile[0]) + 0.5, f64::from(job.stockpile[1]), f64::from(job.stockpile[2]) + 0.5];
                let _ = mob.clear_restriction(host);
                let _ = mob.move_to(host, sp, 1.15);
            }
            true
        }
        HaulStep::Deposit => {
            with_rt(|rt| rt.haul.remove(&animal.id().get()));
            let _ = animal.remove_tag(host, HAULING_TAG);
            let Some(living) = host.living(animal) else { return false };
            let held = living.with_equipment(&*host, EquipmentSlot::MainHand, |v| v.project()).flatten();
            let _ = living.set_equipment(host, EquipmentSlot::MainHand, None);
            if let Some(stack) = held {
                let stockpiles: Vec<Pos> = camp_by_colony(&state.camps, job.colony_id)
                    .map(|c| c.rt.stockpiles.clone())
                    .unwrap_or_default();
                if let Some(rem) = deposit_stack(host, level, &stockpiles, job.stockpile, stack) {
                    let _ = level.spawn_item(
                        host,
                        f64::from(job.stockpile[0]) + 0.5,
                        f64::from(job.stockpile[1]) + 1.1,
                        f64::from(job.stockpile[2]) + 0.5,
                        rem,
                        10,
                    );
                }
            }
            false
        }
    }
}

/// #43: Sunrise removes a tamed monster on Peaceful although the mod says `Deny`, so what it holds for the colony comes off first.
fn give_back_before_peaceful(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) {
    if level.difficulty(&*host) != Some("peaceful") {
        return;
    }
    for id in super::tame::tracked_ids() {
        let Some(animal) = host.entity(id) else { continue };
        if animal.level(&*host) != Some(level) || animal.classification(&*host) != Some(MobCategory::Monster) {
            continue;
        }
        let Some(mut data) = super::read(host, animal) else { continue };
        let tagged = animal.tags(&*host).is_some_and(|t| t.contains(HAULING_TAG));
        let mut hauling = tagged;
        let mut hand = host.living(animal).and_then(|l| l.with_equipment(&*host, EquipmentSlot::MainHand, |v| v.project()).flatten());
        let (key, held) = owed_before_peaceful(&mut data.pack_key, &mut hauling, &mut hand);
        if key != 0 {
            let at = animal.position(&*host).unwrap_or_default();
            drop_pack(host, level, state, key, at);
            let _ = super::write(host, animal, &data);
        }
        if tagged {
            with_rt(|rt| rt.haul.remove(&id));
            let _ = animal.remove_tag(host, HAULING_TAG);
        }
        if held.is_some() {
            drop_main_hand(host, level, animal);
        }
    }
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    give_back_before_peaceful(host, level, state);
    let settings = Settings::of(&state.rules);
    if !settings.animals {
        return;
    }

    // Carry-follow runs every tick so carried patients ride smoothly above the rescuing animal.
    carry_follow_rescues(host);

    if now % STEP_TICKS != 0 {
        return;
    }

    with_rt(|rt| rt.memory.prune(now));

    let ids = super::tame::tracked_ids();
    if ids.is_empty() {
        return;
    }

    let snap = super::allegiance::snapshot().unwrap_or_default();

    for id in ids {
        let Some(animal) = host.entity(id) else {
            left(id);
            continue;
        };
        let animal_pos = animal.position(&*host);
        if animal.is_alive(&*host) != Some(true) {
            if let Some(job) = with_rt(|rt| rt.rescue.get(&id).copied()) {
                abort_rescue(host, id, job, animal_pos);
            }
            if let Some(job) = with_rt(|rt| rt.haul.get(&id).copied()) {
                abort_haul(host, level, animal, job);
            }
            left(id);
            continue;
        }
        let flags = super::tame::live_flags(&*host, animal);
        if !flags.tamed || flags.downed || flags.corpse {
            if let Some(job) = with_rt(|rt| rt.rescue.get(&id).copied()) {
                abort_rescue(host, id, job, animal_pos);
            }
            if let Some(job) = with_rt(|rt| rt.haul.get(&id).copied()) {
                abort_haul(host, level, animal, job);
            }
            continue;
        }
        if host.mob(animal).and_then(|m| m.ai_paused(&*host)) == Some(true) {
            continue;
        }
        let Some(data) = super::read(host, animal) else { continue };
        if data.owner.is_none() {
            continue;
        }
        let kind = crate::engine::kind_of(&*host, animal);
        let def = super::def(&*host, &kind);
        let guards_inherent = def.as_ref().is_some_and(|d| d.guards());
        let hauls_inherent = def.as_ref().is_some_and(|d| d.hauls());
        if !settings.training {
            if hauls_inherent {
                let _ = tick_haul(host, level, state, animal, &data, true, now);
            }
            continue;
        }

        let in_combat = tick_combat(host, level, state, &snap, animal, &data, guards_inherent, now);
        if in_combat {
            if let Some(job) = with_rt(|rt| rt.rescue.get(&id).copied()) {
                abort_rescue(host, id, job, animal_pos);
            }
            if let Some(job) = with_rt(|rt| rt.haul.get(&id).copied()) {
                abort_haul(host, level, animal, job);
            }
            continue;
        }
        let rescuing = tick_rescue(host, level, state, animal, &data, now);
        if rescuing {
            continue;
        }
        let _ = tick_haul(host, level, state, animal, &data, hauls_inherent, now);
    }
}

/// Probe for `reentry_tests`: confirms trained hooks only touch slice-local `RUNTIME`, never `with_state`.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    with_rt(|rt| rt.memory.record_hit(id, id.wrapping_add(1), true, 100));
    let _ = is_busy(id);
    left(id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recent_attacker_is_seen_in_an_old_world() {
        let _guard = crate::engine::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::damage::set_now(500_000);
        remember_hit(92_001, 92_002, true);
        assert_eq!(hurt_by(92_001, 500_000), Some(92_002));
        assert!(with_rt(|rt| rt.memory.recent_melee_target(92_002, 500_000)) == Some(92_001));
        left(92_001);
        left(92_002);
        crate::engine::damage::set_now(0);
    }
}
