//! Breeding and shearing in pastures (spec 5.2, 5.3). H1.

use super::data::{self, AnimalDef};
use super::{hunger, jobs};
use crate::core::camp::{Camp, block_of};
use crate::core::jobs::{Detail, Job, JobKey};
use crate::core::work::HERD_CAP;
use crate::core::{Creature, World};

/// Herd cap for a pasture of `def`: base `HERD_CAP` plus `4 x hut_level` for the matching herder hut (spec 5.2).
pub fn herd_cap(camp: &Camp, def: Option<&AnimalDef>) -> usize {
    let bonus = def
        .and_then(|d| d.herd.as_deref())
        .map(|h| usize::from(jobs::hut_level(camp, h)) * 4)
        .unwrap_or(0);
    HERD_CAP + bonus
}

/// `plan_ranching`: shear the woolly, breed ready pairs (skipping babies and hungry tamed animals;
/// herder hut level raises the herd cap by 4 x level).
pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    let mut herds: std::collections::BTreeMap<(u32, String), Vec<&Creature>> = Default::default();
    let check_hunger = camp.rt.animal_rules.animals && camp.rt.animal_rules.hunger;
    for (zone, a) in &camp.rt.animals {
        herds.entry((*zone, a.kind.clone())).or_default().push(a);
        let starving = check_hunger && a.woolly && a.tamed && w.animal_def(&a.kind)
            .zip(w.animal_data(a.handle))
            .is_some_and(|(def, data)| hunger::gives_nothing(&data, &def, a.baby));
        if a.woolly && !a.baby && !a.downed && !a.corpse && !starving {
            board.push(Job { key: JobKey::Shear { target: a.handle }, at: block_of(a.pos), urgent: false, detail: Detail::Shear });
        }
    }
    for ((zone, kind), herd) in herds {
        let def = w.animal_def(&kind);
        if herd.len() >= herd_cap(camp, def.as_ref()) {
            continue;
        }
        let Some(food) = data::breed_food(&kind, def.as_ref()) else { continue };
        if camp.stock(w, &food) < 2 {
            continue;
        }
        let ready: Vec<&&Creature> = herd
            .iter()
            .filter(|a| a.can_breed && !a.baby && !a.downed && !a.corpse)
            .filter(|a| {
                if !check_hunger || !a.tamed {
                    return true;
                }
                match (def.as_ref(), w.animal_data(a.handle)) {
                    (Some(d), Some(data)) => hunger::hunger_stage(&data, d, a.baby).may_breed(),
                    _ => true,
                }
            })
            .take(2)
            .collect();
        if ready.len() < 2 {
            continue;
        }
        board.push(Job {
            key: JobKey::Breed { zone, kind: kind.clone() },
            at: block_of(ready[0].pos),
            urgent: false,
            detail: Detail::Breed { food, pair: [ready[0].handle, ready[1].handle] },
        });
    }
}
