//! EV13 heart attack: a timed condition a doctor has to treat before its deadline.

use super::World;
use super::camp::Camp;
use super::traders::SCAN;
use crate::line;
use serde::{Deserialize, Serialize};

/// Ticks to treat an attack (6 game hours): a treatment cures until the attack is marked failed, up to `SCAN` before `until`, and never after.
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
    /// The last pass that saw the colonist; 0 is unknown.
    #[serde(default)]
    pub seen: u64,
}

impl HeartAttack {
    /// The one deadline rule: camp actions run before the pass, so the last pass before `until` ends it.
    fn expired(&self, now: u64) -> bool {
        now.saturating_add(SCAN) >= self.until
    }
}

impl Camp {
    pub(crate) fn start_heart_attack(&mut self, i: usize, w: &mut dyn World, now: u64) {
        self.colonists[i].body.heart_attack = Some(HeartAttack {
            until: now + WINDOW,
            failed: false,
            seen: now,
        });
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.heart_attack",
            "%s is having a heart attack and needs a doctor now.",
            self.colonists[i].name.clone()
        ));
        self.sync_body(i, w, now);
    }

    /// Unobserved time pauses the window: a gap over `SCAN` between sightings (unloaded, carried off, no pass) is added back, and that pass never fails.
    pub(crate) fn cardiac_pass(&mut self, w: &mut dyn World, now: u64) {
        for i in 0..self.colonists.len() {
            let c = &mut self.colonists[i];
            let Some(attack) = c.body.heart_attack.as_mut() else {
                continue;
            };
            if self.rt.body_dead.contains(&c.id) || w.colonist_pos(c.id).is_none() {
                continue;
            }
            if !attack.failed {
                let seen = std::mem::replace(&mut attack.seen, now);
                if seen == 0 {
                    continue;
                }
                let gap = now.saturating_sub(seen);
                if gap > SCAN {
                    let until = attack.until.saturating_add(gap - SCAN);
                    attack.until = until.max(now.saturating_add(SCAN + 1));
                    continue;
                }
                if !attack.expired(now) {
                    continue;
                }
                attack.failed = true;
            }
            self.sync_body(i, w, now);
        }
    }

    /// Who can be struck: the earlier-joined half of the loaded adults (a doctor cannot reach the others); age plays no part (blocked arteries cover it, `chronic.rs`), and `joined = 0` legacy saves tie on id.
    pub(crate) fn cardiac_candidates(&self, w: &dyn World, now: u64) -> Vec<usize> {
        let mut out: Vec<usize> = (0..self.colonists.len())
            .filter(|&i| {
                let c = &self.colonists[i];
                c.prisoner.is_none()
                    && c.leaving.is_none()
                    && !c.is_child(now)
                    && c.body.heart_attack.is_none()
                    && !c.body.is_dead()
                    && w.colonist_pos(c.id).is_some()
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
