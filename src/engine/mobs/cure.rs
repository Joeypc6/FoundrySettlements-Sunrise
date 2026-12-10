use crate::core::Work;
use crate::core::events::{Guest, Role, STAY_MAX};
use crate::core::infected::Stage;
use crate::core::mobs::cure::{CURE_TICKS, Treatment};
use crate::engine::state::{self, State};
use crate::engine::village_infect::{self, DoctorCure};
use mod_api::*;
use std::collections::BTreeSet;
use std::sync::Mutex;

static QUEUE: Mutex<BTreeSet<(u128, u128, u64)>> = Mutex::new(BTreeSet::new());
const HELD: &str = "foundry.held";

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, _now: u64) {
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
        for a in &camp.rt.downed_animals {
            if a.kind != "minecraft:zombie_villager" {
                continue;
            }
            let Some(uuid) = state.creatures.get(&a.handle).copied() else {
                continue;
            };
            let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else {
                continue;
            };
            let available = camp
                .hospital_beds()
                .into_iter()
                .any(|bed| crate::core::mobs::cure::free_bed_for(camp, bed, Some(a.handle)));
            let held = a.downed
                && (available
                    || camp
                        .cures
                        .iter()
                        .any(|t| t.zombie == uuid && camp.hospital_beds().contains(&t.bed)));
            if held {
                let _ = entity.add_tag(host, HELD);
            } else {
                let _ = entity.remove_tag(host, HELD);
            }
        }
        let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        for t in &camp.cures {
            if t.progress >= CURE_TICKS {
                queue.insert((camp.owner, t.zombie, t.started));
            }
        }
    }
}

fn current(state: &State, owner: u128, zombie: u128, started: u64) -> Option<Treatment> {
    let camp = state.camps.iter().find(|c| c.owner == owner)?;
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

pub fn drain(host: &mut dyn ServerHost, level: LevelRef, now: u64) {
    let requests = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|e| e.into_inner()));
    for (owner, zombie, started) in requests {
        let Some(treatment) =
            state::try_with_state(|s| current(s, owner, zombie, started)).flatten()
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
                    if let Some(camp) = s.camps.iter_mut().find(|c| c.owner == owner) {
                        camp.cures
                            .retain(|t| !(t.zombie == zombie && t.started == started));
                        s.dirty = true;
                    }
                });
            }
            DoctorCure::Wild => {
                let Some(guest) =
                    level.spawn_mob(host, crate::engine::COLONIST, pos, SpawnReason::Event)
                else {
                    continue;
                };
                let Some(guest_uuid) = guest.uuid(host) else {
                    guest.discard(host);
                    continue;
                };
                let added = state::try_with_state(|s| {
                    let still_wild = !s
                        .camps
                        .iter()
                        .any(|c| c.infected.iter().any(|r| r.stage == Stage::Zombie(zombie)));
                    if !still_wild
                        || current(s, owner, zombie, started).as_ref() != Some(&treatment)
                    {
                        return false;
                    }
                    let Some(camp) = s.camps.iter_mut().find(|c| c.owner == owner) else {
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
            }
        }
    }
}

pub fn reset() {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camp::Camp;

    #[test]
    fn queued_treatment_must_still_match_owner_target_start_and_bed() {
        let bed = [1, 64, 0];
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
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
}
