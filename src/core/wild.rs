//! Wild person event (#439): tamed by a handler, or knocked down and then rescued like a crash survivor.

use super::camp::{Camp, block_of};
use super::events::{CARRY_TIMEOUT, DOWNED_FOR, Guest, NEAR2, Rescue, Role, STAY_MAX};
use super::jail::Duty;
use super::recreation::roll;
use super::{Work, World, dist2};
use crate::line;

pub const TAME_LEVEL: u32 = 7;
/// Pause after a failed attempt.
pub const TAME_RETRY: u64 = 1_000;
/// A blow that leaves this much health or less knocks them down.
pub const KNOCKDOWN_HEALTH: f32 = 6.0;

/// Who dealt a hit: a player, another living thing, or no one (fire, a fall).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attacker {
    Player,
    Mob,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blow {
    Lands,
    KnocksDown,
    /// A mob cannot finish off a wild person who is already down.
    Shrugged,
}

pub fn blow(down: bool, by: Attacker, health: f32, damage: f32) -> Blow {
    match by {
        Attacker::Mob if down => Blow::Shrugged,
        Attacker::Player | Attacker::Mob if !down && health - damage <= KNOCKDOWN_HEALTH => Blow::KnocksDown,
        _ => Blow::Lands,
    }
}

fn tame_chance(level: u32) -> u64 {
    u64::from(40 + 5 * level.saturating_sub(TAME_LEVEL)).min(90)
}

impl Camp {
    pub(crate) fn wild_step(&mut self, w: &mut dyn World, now: u64, g: &Guest, next_try: u64) {
        let tamer = |c: &super::camp::Colonist| matches!(c.duty, Some(Duty::Tame { guest, .. }) if guest == g.uuid);
        if self.colonists.iter().any(tamer) {
            return;
        }
        if now >= next_try && self.room() {
            let Some(at) = w.guest_pos(g.uuid).map(block_of) else {
                return;
            };
            let pick = (0..self.colonists.len())
                .filter(|&i| {
                    let c = &self.colonists[i];
                    c.prisoner.is_none()
                        && c.duty.is_none()
                        && c.leaving.is_none()
                        && !c.asleep
                        && !c.sick
                        && !c.drafted
                        && c.skill(Work::Ranch) >= TAME_LEVEL
                        && (c.hired == Some(Work::Ranch) || c.priorities.get(Work::Ranch).is_some())
                })
                .filter_map(|i| Some((i, dist2(w.colonist_pos(self.colonists[i].id)?, at))))
                .filter(|(_, d)| *d < 60.0 * 60.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = pick {
                self.abort(i);
                self.colonists[i].duty = Some(Duty::Tame {
                    guest: g.uuid,
                    since: now,
                });
                self.colonists[i].status = line!(
                    "status.foundry_settlements.taming",
                    "Taming %s",
                    g.name.clone()
                );
                return;
            }
        }
        let r = roll((g.uuid as u64) ^ (now / 400));
        let spot = self.meeting_spot();
        w.guest_walk(
            g.uuid,
            [
                spot[0] + (r % 17) as i32 - 8,
                spot[1],
                spot[2] + ((r >> 8) % 17) as i32 - 8,
            ],
            0.7,
        );
    }

    pub(crate) fn tame_round(
        &mut self,
        w: &mut dyn World,
        i: usize,
        now: u64,
        guest: u128,
        since: u64,
        pos: Option<[f64; 3]>,
    ) -> (bool, Option<Duty>) {
        let id = self.colonists[i].id;
        let keep = Some(Duty::Tame { guest, since });
        let Some(g) = self
            .trade
            .guests
            .iter()
            .find(|g| g.uuid == guest && !g.leaving)
            .cloned()
        else {
            return (true, None);
        };
        let (Role::Wild { skill, level, .. }, Some(pos), Some(at)) =
            (g.role.clone(), pos, w.guest_pos(guest))
        else {
            return (true, None);
        };
        let again = |this: &mut Camp| {
            if let Some(x) = this.trade.guests.iter_mut().find(|x| x.uuid == guest) {
                x.role = Role::Wild {
                    skill,
                    level,
                    next_try: now + TAME_RETRY,
                };
            }
        };
        if now > since + CARRY_TIMEOUT {
            again(self);
            return (true, None);
        }
        if dist2(pos, block_of(at)) > NEAR2 {
            super::infest::civil_walk(self, i, w, block_of(at), 1.0);
            return (false, keep);
        }
        let tamer = self.colonists[i].name.clone();
        let r = roll(self.seed() ^ (guest as u64) ^ now);
        let sure = self.colonists[i].inspired(super::inspirations::Kind::InspiredTaming, now);
        if (sure || r % 100 < tame_chance(self.colonists[i].skill(Work::Ranch)))
            && self.join_guest(guest, now).is_some()
        {
            self.rt.jail.notes.push(line!(
                "message.foundry_settlements.wild_tamed",
                "%s was tamed by %s and joined the camp.",
                g.name,
                tamer
            ));
            if sure {
                self.spend_inspiration(i);
            }
        } else {
            self.rt.jail.notes.push(line!(
                "message.foundry_settlements.wild_shy",
                "%s shied away from %s.",
                g.name,
                tamer
            ));
            again(self);
        }
        (true, None)
    }

    /// A wild person goes down and waits for rescue. False when `uuid` is none of ours.
    pub fn knock_down_wild(&mut self, uuid: u128) -> bool {
        let Some(g) = self.trade.guests.iter_mut().find(|g| g.uuid == uuid) else {
            return false;
        };
        let Role::Wild { skill, level, .. } = g.role else {
            return false;
        };
        g.role = Role::Survivor {
            skill,
            level,
            rescue: Rescue::Down,
            capture: false,
        };
        g.wild = true;
        g.leaving = false;
        g.told = false;
        g.leaves = g.arrived + STAY_MAX + DOWNED_FOR;
        let name = g.name.clone();
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.wild_down",
            "%s was knocked down and needs rescue: build a hospital bed.",
            name
        ));
        true
    }
}

#[cfg(test)]
#[path = "tests/wild_tests.rs"]
mod wild_tests;
