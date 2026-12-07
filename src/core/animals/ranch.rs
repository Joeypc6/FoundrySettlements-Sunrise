//! Breeding and shearing in pastures (spec 5.3). H1.

use super::data;
use crate::core::camp::{Camp, block_of};
use crate::core::jobs::{Detail, Job, JobKey};
use crate::core::work::HERD_CAP;
use crate::core::{Creature, World};

/// `plan_ranching`: shear the woolly, breed ready pairs (skipping babies). H1 extends it.
pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    let mut herds: std::collections::BTreeMap<(u32, String), Vec<&Creature>> = Default::default();
    for (zone, a) in &camp.rt.animals {
        herds.entry((*zone, a.kind.clone())).or_default().push(a);
        if a.woolly && !a.baby && !a.downed && !a.corpse {
            board.push(Job { key: JobKey::Shear { target: a.handle }, at: block_of(a.pos), urgent: false, detail: Detail::Shear });
        }
    }
    for ((zone, kind), herd) in herds {
        if herd.len() >= HERD_CAP {
            continue;
        }
        let def = w.animal_def(&kind);
        let Some(food) = data::breed_food(&kind, def.as_ref()) else { continue };
        if camp.stock(w, &food) < 2 {
            continue;
        }
        let ready: Vec<&&Creature> = herd.iter().filter(|a| a.can_breed && !a.baby && !a.downed && !a.corpse).take(2).collect();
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
