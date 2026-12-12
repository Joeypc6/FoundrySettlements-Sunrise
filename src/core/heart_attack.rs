//! EV13 heart attack: a timed condition a doctor has to treat before its deadline.

use super::World;
use super::camp::Camp;
use serde::{Deserialize, Serialize};

/// Ticks a doctor has to treat an attack: 6 game hours.
pub const WINDOW: u64 = 6_000;
/// The `Wound::injury` of the attack's entry in `Body::needing_tend`: it is no part's injury.
pub const CARDIAC: usize = usize::MAX;
/// The most consciousness a colonist keeps during an attack (downed, and urgent).
pub const CONSCIOUSNESS: f32 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeartAttack {
    pub until: u64,
    #[serde(default)]
    pub failed: bool,
}

impl Camp {
    /// Ends the attacks that ran out of time; an unloaded colonist is judged once loaded.
    pub(crate) fn cardiac_pass(&mut self, w: &mut dyn World, now: u64) {
        for i in 0..self.colonists.len() {
            let c = &mut self.colonists[i];
            let Some(attack) = c.body.heart_attack.as_mut() else {
                continue;
            };
            if now < attack.until
                || self.rt.body_dead.contains(&c.id)
                || w.colonist_pos(c.id).is_none()
            {
                continue;
            }
            attack.failed = true;
            self.sync_body(i, w, now);
        }
    }

    /// Who can be struck: the earlier-joined half of the adults; "older" is a tenure proxy (no age exists), and `joined = 0` legacy saves tie on id.
    pub(crate) fn cardiac_candidates(&self, now: u64) -> Vec<usize> {
        let mut out: Vec<usize> = (0..self.colonists.len())
            .filter(|&i| {
                let c = &self.colonists[i];
                c.prisoner.is_none()
                    && c.leaving.is_none()
                    && !c.is_child(now)
                    && c.body.heart_attack.is_none()
                    && !c.body.is_dead()
            })
            .collect();
        out.sort_by_key(|&i| (self.colonists[i].joined, self.colonists[i].id));
        out.truncate(out.len().div_ceil(2));
        out
    }
}

#[cfg(test)]
#[path = "tests/heart_attack_tests.rs"]
mod heart_attack_tests;
