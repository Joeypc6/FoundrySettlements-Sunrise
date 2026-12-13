use crate::core::events::{Guest, Role, STAY_MAX};
use crate::core::infected::Stage;
use crate::core::mobs::cure::{Treatment, CURE_TICKS};
use crate::core::Work;
use crate::engine::state::{self, State};
use crate::engine::village_infect::{self, DoctorCure};
use mod_api::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

static QUEUE: Mutex<BTreeSet<(u32, u128, u64)>> = Mutex::new(BTreeSet::new());
static RELOADED: Mutex<BTreeSet<u128>> = Mutex::new(BTreeSet::new());

pub(crate) struct DownedZombie {
    pub entity: EntityRef,
    pub uuid: u128,
    pub pos: [f64; 3],
}

pub(super) fn claimed_chunk(claim: &crate::core::claims::Claim, chunk: [i32; 2]) -> bool {
    let heart = crate::core::claims::chunk(claim.heart());
    let radius = i64::from(claim.radius);
    (i64::from(chunk[0]) - i64::from(heart[0])).abs() <= radius
        && (i64::from(chunk[1]) - i64::from(heart[1])).abs() <= radius
}

pub(crate) fn downed_in_claim(
    host: &mut dyn ServerHost,
    level: LevelRef,
    claim: &crate::core::claims::Claim,
) -> Result<Vec<DownedZombie>, LevelReadError> {
    let (min_y, height) = level.height(host).ok_or(LevelReadError::Unavailable)?;
    let mut chunks = Vec::new();
    level.visit_loaded_chunks(&*host, &mut |chunk| {
        if claimed_chunk(claim, chunk.pos())
            && chunk.loaded(&*host)
            && chunk.status(&*host) == Some(ChunkStatus::Full)
        {
            chunks.push(chunk.pos());
        }
        std::ops::ControlFlow::Continue(())
    })?;
    let mut found = Vec::new();
    for chunk in chunks {
        let x = f64::from(chunk[0]) * 16.0;
        let z = f64::from(chunk[1]) * 16.0;
        level.visit_entities_in(
            &*host,
            [x, f64::from(min_y), z],
            [x + 16.0, f64::from(min_y) + f64::from(height), z + 16.0],
            &mut |entity| {
                let Some(pos) = entity.position(&*host) else {
                    return std::ops::ControlFlow::Continue(());
                };
                if !pos.iter().all(|v| v.is_finite()) {
                    return std::ops::ControlFlow::Continue(());
                }
                let block = pos.map(|v| v.floor() as i32);
                if crate::core::claims::chunk(block) != chunk
                    || !claim.holds(block)
                    || host.living(entity).is_none()
                    || entity.is_alive(&*host) != Some(true)
                    || entity
                        .kind(&*host)
                        .and_then(|kind| kind.id(&*host))
                        .is_none_or(|kind| kind.as_str() != "minecraft:zombie_villager")
                    || !entity
                        .tags(&*host)
                        .is_some_and(|tags| tags.contains(crate::core::animals::TAG_DOWNED))
                    || crate::engine::animals::is_corpse(&*host, entity)
                {
                    return std::ops::ControlFlow::Continue(());
                }
                found.push((entity, pos));
                std::ops::ControlFlow::Continue(())
            },
        )?;
    }
    Ok(found
        .into_iter()
        .filter_map(|(entity, pos)| {
            entity
                .uuid(host)
                .map(|uuid| DownedZombie { entity, uuid, pos })
        })
        .collect())
}

pub fn register(_r: &mut dyn Registrar) {}

pub(crate) fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    if kind != "minecraft:zombie_villager"
        || host.level(crate::engine::DIMENSION).is_none_or(|level| entity.level(host) != Some(level))
        || !entity.tags(host).is_some_and(|tags| tags.contains(crate::core::animals::TAG_DOWNED) && tags.contains("foundry.held"))
    {
        return;
    }
    if let Some(uuid) = entity.uuid(host) {
        RELOADED.lock().unwrap_or_else(|e| e.into_inner()).insert(uuid);
    }
}

fn reloaded_held(camps: &[crate::core::camp::Camp], uuid: u128, pos: [f64; 3]) -> bool {
    let handle = (uuid as u64) ^ ((uuid >> 64) as u64);
    camps.iter().any(|camp| {
        crate::core::claims::Claim::of(camp).holds(pos.map(|v| v.floor() as i32))
            && patient_has_bed(camp, handle, uuid)
    })
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, _now: u64) {
    let mut decisions = BTreeMap::<u128, bool>::new();
    if state.camps.iter().all(|camp| camp.rt.last_plan.is_some()) {
        let reloaded = std::mem::take(&mut *RELOADED.lock().unwrap_or_else(|e| e.into_inner()));
        for uuid in reloaded {
            let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { continue };
            if entity.uuid(host) != Some(uuid) || entity.level(&*host) != Some(level)
                || entity.is_alive(&*host) != Some(true) || host.living(entity).is_none()
                || entity.kind(&*host).and_then(|kind| kind.id(&*host)).is_none_or(|kind| kind.as_str() != "minecraft:zombie_villager")
                || !entity.tags(&*host).is_some_and(|tags| tags.contains(crate::core::animals::TAG_DOWNED))
                || crate::engine::animals::is_corpse(&*host, entity)
            { continue; }
            let Some(pos) = entity.position(&*host).filter(|pos| pos.iter().all(|v| v.is_finite())) else {
                RELOADED.lock().unwrap_or_else(|e| e.into_inner()).insert(uuid);
                continue;
            };
            let held = reloaded_held(&state.camps, uuid, pos);
            if held {
                for camp in &mut state.camps {
                    if reloaded_held(std::slice::from_ref(camp), uuid, pos) {
                        camp.rt.cure_held.insert(uuid);
                    }
                }
            }
            decisions.insert(uuid, held);
        }
    }
    for camp in &state.camps {
        for &uuid in &camp.rt.cure_held {
            let held = level.entity_by_uuid(&*host, EntityUuid(uuid)).is_some_and(|entity| {
                entity.uuid(host) == Some(uuid)
                    && entity.is_alive(&*host) == Some(true)
                    && host.living(entity).is_some()
                    && entity.kind(&*host).and_then(|kind| kind.id(&*host)).is_some_and(|kind| kind.as_str() == "minecraft:zombie_villager")
                    && entity.tags(&*host).is_some_and(|tags| tags.contains(crate::core::animals::TAG_DOWNED))
                    && !crate::engine::animals::is_corpse(&*host, entity)
                    && entity.position(&*host).is_some_and(|pos| pos.iter().all(|v| v.is_finite()) && reloaded_held(std::slice::from_ref(camp), uuid, pos))
            });
            decisions.entry(uuid).and_modify(|value| *value |= held).or_insert(held);
        }
    }
    for camp in &mut state.camps {
        let before = camp.cures.len();
        camp.cures.retain(|t| {
            level
                .entity_by_uuid(&*host, EntityUuid(t.zombie))
                .is_none_or(|entity| {
                    entity.is_alive(&*host) == Some(true)
                        && entity
                            .tags(&*host)
                            .is_some_and(|tags| tags.contains(crate::core::animals::TAG_DOWNED))
                })
        });
        if before != camp.cures.len() {
            state.dirty = true;
        }
        let claim = crate::core::claims::Claim::of(camp);
        for &(handle, uuid) in &camp.rt.cure_candidates {
            let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { continue };
            let eligible = entity.uuid(host) == Some(uuid)
                && entity.is_alive(&*host) == Some(true)
                && host.living(entity).is_some()
                && entity.kind(&*host).and_then(|kind| kind.id(&*host))
                    .is_some_and(|kind| kind.as_str() == "minecraft:zombie_villager")
                && entity.tags(&*host).is_some_and(|tags| tags.contains(crate::core::animals::TAG_DOWNED))
                && !crate::engine::animals::is_corpse(&*host, entity)
                && entity.position(&*host).is_some_and(|pos| pos.iter().all(|v| v.is_finite()) && claim.holds(pos.map(|v| v.floor() as i32)));
            let held = eligible && patient_has_bed(camp, handle, uuid);
            decisions.entry(uuid).and_modify(|value| *value |= held).or_insert(held);
            if held {
                camp.rt.cure_held.insert(uuid);
            }
        }
        let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        for t in &camp.cures {
            if camp.colony_id != 0 && t.progress >= CURE_TICKS {
                queue.insert((camp.colony_id, t.zombie, t.started));
            }
        }
    }
    for (uuid, held) in decisions {
        let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else {
            for camp in &mut state.camps {
                camp.rt.cure_held.remove(&uuid);
            }
            continue;
        };
        crate::engine::animals::table::set_mob_tag(host, entity, crate::core::mobs::traits::MobTag::Held, held);
        if !held {
            for camp in &mut state.camps {
                camp.rt.cure_held.remove(&uuid);
            }
        }
    }
}

fn patient_has_bed(camp: &crate::core::camp::Camp, handle: u64, uuid: u128) -> bool {
    let beds = camp.hospital_beds();
    beds.iter().any(|&bed| crate::core::mobs::cure::free_bed_for(camp, bed, Some(handle)))
        || camp.cures.iter().any(|t| t.zombie == uuid && beds.contains(&t.bed))
}

fn current(state: &State, colony_id: u32, zombie: u128, started: u64) -> Option<Treatment> {
    if colony_id == 0 {
        return None;
    }
    let camp = state.camps.iter().find(|c| c.colony_id == colony_id)?;
    camp.cures
        .iter()
        .find(|t| {
            t.zombie == zombie
                && t.started == started
                && t.progress >= CURE_TICKS
                && camp.hospital_beds().contains(&t.bed)
        })
        .cloned()
}

fn finish_recorded(state: &mut State, colony_id: u32, zombie: u128, started: u64) {
    if let Some(camp) = state
        .camps
        .iter_mut()
        .find(|c| colony_id != 0 && c.colony_id == colony_id)
    {
        camp.cures
            .retain(|t| !(t.zombie == zombie && t.started == started));
        state.dirty = true;
    }
}

fn spawn_before_commit<C: ?Sized, T>(context: &mut C, spawn: impl FnOnce(&mut C) -> Option<T>, commit: impl FnOnce(&mut C, T)) {
    if let Some(spawned) = spawn(context) {
        commit(context, spawned);
    }
}

pub fn drain(host: &mut dyn ServerHost, level: LevelRef, now: u64) {
    let requests = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|e| e.into_inner()));
    for (colony_id, zombie, started) in requests {
        let Some(treatment) =
            state::try_with_state(|s| current(s, colony_id, zombie, started)).flatten()
        else {
            continue;
        };
        let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(zombie)) else {
            continue;
        };
        let Some(pos) = entity.position(&*host) else {
            continue;
        };
        if !entity
            .tags(&*host)
            .is_some_and(|tags| tags.contains(crate::core::animals::TAG_DOWNED))
            || !crate::core::animals::rescue::is_on_bed(pos, treatment.bed)
        {
            continue;
        }
        match village_infect::cured(host, level, zombie) {
            DoctorCure::Retry => continue,
            DoctorCure::Cured => {
                state::try_with_state(|s| {
                    finish_recorded(s, colony_id, zombie, started);
                });
            }
            DoctorCure::Wild => {
                spawn_before_commit(host, |host| level.spawn_mob(host, crate::engine::COLONIST, pos, SpawnReason::Event), |host, guest| {
                    let Some(guest_uuid) = guest.uuid(host) else {
                        guest.discard(host);
                        return;
                    };
                    let added = state::try_with_state(|s| {
                        let still_wild = !s
                            .camps
                            .iter()
                            .any(|c| c.infected.iter().any(|r| r.stage == Stage::Zombie(zombie)));
                        if !still_wild
                            || current(s, colony_id, zombie, started).as_ref() != Some(&treatment)
                        {
                            return false;
                        }
                        let Some(camp) = s.camps.iter_mut().find(|c| c.colony_id == colony_id) else {
                            return false;
                        };
                        camp.trade.guests.push(Guest {
                            uuid: guest_uuid,
                            name: "Wanderer".into(),
                            role: Role::Wanderer {
                                skill: Work::Farm,
                                level: 0,
                            },
                            arrived: now,
                            leaves: now.saturating_add(STAY_MAX),
                            edge: camp.center,
                            ..Guest::default()
                        });
                        camp.cures
                            .retain(|t| !(t.zombie == zombie && t.started == started));
                        s.dirty = true;
                        true
                    })
                    .unwrap_or(false);
                    if added {
                        crate::engine::colonist_joined(host, guest);
                        let _ = guest.set_custom_name(host, Some(Text::literal("Wanderer")));
                        entity.discard(host);
                    } else {
                        guest.discard(host);
                    }
                });
            }
        }
    }
}

pub fn reset() {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).clear();
    RELOADED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camp::Camp;

    #[test]
    fn refused_wild_cure_spawn_preserves_patient_and_treatment() {
        let bed = [1, 64, 0];
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        camp.colony_id = 1;
        camp.rt.beds.push(bed);
        camp.rt.doctor_beds.push(bed);
        camp.cures.push(Treatment { zombie: 42, bed, started: 10, progress: CURE_TICKS });
        let mut state = State::default();
        state.camps.push(camp);
        let mut patient_alive = true;
        let mut context = (&mut state, &mut patient_alive);
        spawn_before_commit(&mut context, |_| None::<u128>, |(state, alive), _| {
            finish_recorded(state, 1, 42, 10);
            **alive = false;
        });
        assert!(patient_alive);
        assert!(current(&state, 1, 42, 10).is_some());
        assert!(state.camps[0].trade.guests.is_empty());
        assert!(!state.dirty);
    }

    #[test]
    fn claim_chunks_follow_hall_radius_and_negative_coordinates() {
        let mut camp = Camp::new(1, "Test", [1000, 64, 1000]);
        camp.hall = Some([-1, 64, -17]);
        camp.claim_radius = 2;
        let claim = crate::core::claims::Claim::of(&camp);
        assert!(claimed_chunk(&claim, [-3, -4]));
        assert!(claimed_chunk(&claim, [1, 0]));
        assert!(!claimed_chunk(&claim, [-4, -4]));
        assert!(!claimed_chunk(&claim, [1, 1]));
        let mut empty = claim;
        empty.radius = -1;
        assert!(!claimed_chunk(&empty, [-1, -2]));
    }

    #[test]
    fn held_bed_eligibility_tracks_occupancy_and_saved_treatment() {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        let bed = [1, 64, 0];
        camp.rt.beds.push(bed);
        camp.rt.doctor_beds.push(bed);
        assert!(patient_has_bed(&camp, 42, 42));
        camp.rt.downed_animals.push(crate::core::Creature { handle: 7, downed: true, pos: [1.5, 64.0, 0.5], ..Default::default() });
        assert!(!patient_has_bed(&camp, 42, 42));
        assert!(patient_has_bed(&camp, 7, 7));
        camp.cures.push(Treatment { zombie: 42, bed, started: 0, progress: 10 });
        assert!(patient_has_bed(&camp, 42, 42));
        camp.rt.doctor_beds.clear();
        assert!(!patient_has_bed(&camp, 42, 42));
    }

    #[test]
    fn reloaded_hold_uses_current_claim_and_bed_or_treatment() {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        let bed = [1, 64, 0];
        let pos = [0.5, 64.0, 0.5];
        assert!(!reloaded_held(std::slice::from_ref(&camp), 42, pos));
        camp.rt.beds.push(bed);
        camp.rt.doctor_beds.push(bed);
        assert!(reloaded_held(std::slice::from_ref(&camp), 42, pos));
        camp.cures.push(Treatment { zombie: 7, bed, started: 0, progress: 0 });
        assert!(!reloaded_held(std::slice::from_ref(&camp), 42, pos));
        camp.cures[0].zombie = 42;
        assert!(reloaded_held(std::slice::from_ref(&camp), 42, pos));
        assert!(!reloaded_held(&[camp], 42, [10000.0, 64.0, 0.0]));
    }

    #[test]
    fn queued_treatment_must_still_match_colony_target_start_and_bed() {
        let bed = [1, 64, 0];
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        camp.colony_id = 1;
        camp.rt.beds.push(bed);
        camp.rt.doctor_beds.push(bed);
        camp.cures.push(Treatment {
            zombie: 42,
            bed,
            started: 10,
            progress: CURE_TICKS - 1,
        });
        let mut state = State::default();
        state.camps.push(camp);
        assert!(current(&state, 1, 42, 10).is_none());
        state.camps[0].cures[0].progress = CURE_TICKS;
        assert!(current(&state, 1, 42, 10).is_some());
        assert!(current(&state, 1, 42, 11).is_none());
        assert!(current(&state, 1, 43, 10).is_none());
        assert!(current(&state, 2, 42, 10).is_none());
        state.camps[0].rt.doctor_beds.clear();
        assert!(current(&state, 1, 42, 10).is_none());
    }

    #[test]
    fn colonies_with_the_same_owner_complete_independently() {
        let bed = [1, 64, 0];
        let mut first = Camp::new(99, "First", [0, 64, 0]);
        first.colony_id = 1;
        first.rt.beds.push(bed);
        first.rt.doctor_beds.push(bed);
        first.cures.push(Treatment {
            zombie: 10,
            bed,
            started: 5,
            progress: CURE_TICKS,
        });
        let mut second = Camp::new(99, "Second", [100, 64, 0]);
        second.colony_id = 2;
        second.rt.beds.push(bed);
        second.rt.doctor_beds.push(bed);
        second.cures.push(Treatment {
            zombie: 20,
            bed,
            started: 5,
            progress: CURE_TICKS,
        });
        let mut state = State::default();
        state.camps.extend([first, second]);
        assert!(current(&state, 2, 20, 5).is_some());
        assert!(current(&state, 1, 20, 5).is_none());
        assert!(current(&state, 0, 20, 5).is_none());
        finish_recorded(&mut state, 2, 20, 5);
        assert!(current(&state, 2, 20, 5).is_none());
        assert!(current(&state, 1, 10, 5).is_some());
    }
}
