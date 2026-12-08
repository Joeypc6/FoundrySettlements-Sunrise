//! Random events with possible recruits (RC3), after the colony sim's wanderer, refugee and pod-crash
//! incidents: a wanderer joins, a refugee flees raiders (shelter them and fight), a crash survivor lies
//! downed (a colonist carries them to a hospital bed, where they may join, or to a prison cell as a
//! captive), and a Tavern visitor can be recruited after a stay. Events fire on a seeded schedule with
//! per-kind cooldowns (`/foundry event <kind>` forces one). The people are *guests*: `colonist` entities
//! that are no colonists until they join, the same way traders walk in (`traders.rs`).

use super::camp::{Camp, block_of};
use super::factions::Why;
use super::jail::Duty;
use super::people::{self, EventKind};
use super::prison;
use super::recreation::roll;
use super::traders::{DAY, centre, pick_name};
use super::{ColonistId, Line, Pos, WORKS, Work, World, dist2};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// No random event in the colony's first days.
pub const FIRST_EVENT_DAY: u64 = 3;
/// How long a Tavern visitor must stay before joining for free.
pub const TAVERN_STAY: u64 = DAY;
/// How long a rescued survivor rests before deciding.
pub const HEAL_FOR: u64 = 6_000;
/// How long a downed survivor lasts without help.
pub const DOWNED_FOR: u64 = 2 * DAY;
/// How long a hireling or a wanderer waits around.
pub const STAY_MAX: u64 = 3 * DAY;
/// A refugee in shelter and out of danger asks to join after this.
pub const SHELTER_FOR: u64 = 1_000;
/// Squared distance that counts as "there".
const THERE2: f64 = 6.0 * 6.0;
const NEAR2: f64 = 3.0 * 3.0;
/// A carry that takes longer than this is given up.
const CARRY_TIMEOUT: u64 = 6_000;

/// The random events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Kind {
    Wanderer,
    Refugee,
    Crash,
    Visitor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventTarget {
    Recruit(Kind),
    Mob(super::mobs::MobEventKind),
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Wanderer, Kind::Refugee, Kind::Crash, Kind::Visitor];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Wanderer => "wanderer",
            Kind::Refugee => "refugee",
            Kind::Crash => "crash",
            Kind::Visitor => "visitor",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(s))
    }

    pub fn parse_command(s: &str) -> Option<EventTarget> {
        if let Some(k) = Kind::parse(s) {
            return Some(EventTarget::Recruit(k));
        }
        super::mobs::MobEventKind::parse(s).map(EventTarget::Mob)
    }

    /// Ticks before the same event may fire again.
    pub fn cooldown(self) -> u64 {
        match self {
            Kind::Wanderer => 3 * DAY,
            Kind::Refugee => 5 * DAY,
            Kind::Crash => 7 * DAY,
            Kind::Visitor => 4 * DAY,
        }
    }
}

/// Where a crash survivor is in being rescued.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rescue {
    /// Lying where they fell.
    Down,
    /// A colonist has them (to a bed or a cell).
    Carried,
    /// A player carries them (Carry On): no entity in the world.
    Held,
    /// In a hospital bed, healing since.
    Resting { since: u64, bed: Pos },
}

/// What a guest is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Role {
    /// A trader's guard.
    #[default]
    Escort,
    /// Looks for work: for a fee, or free after a stay at the Tavern.
    Hireable { skill: Work, level: u32, fee: u32, tavern: bool },
    /// Walks in and joins.
    Wanderer { skill: Work, level: u32 },
    /// Flees raiders to the camp.
    Refugee { skill: Work, level: u32, sheltered: Option<u64> },
    /// Downed after a transport pod crash.
    Survivor { skill: Work, level: u32, rescue: Rescue, capture: bool },
    // VILLAGES-V2: adopted former villager who never leaves and hires free.
    Settler { skill: Work, level: u32 },
    // VILLAGES-V2: cured former colonist awaiting free re-hire.
    Cured,
    // KIDNAP K7b (begin): rumour messenger walking in with a letter.
    Messenger,
    // KIDNAP K7b (end)
}

impl Role {
    pub fn hire_fee(&self) -> Option<u32> {
        match self {
            Role::Hireable { fee, .. } => Some(*fee),
            Role::Settler { .. } | Role::Cured => Some(0),
            Role::Escort | Role::Wanderer { .. } | Role::Refugee { .. } | Role::Survivor { .. } | Role::Messenger => None,
        }
    }
}

/// A person at the camp who is no colonist (yet).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Guest {
    pub uuid: u128,
    pub name: String,
    pub role: Role,
    pub arrived: u64,
    pub leaves: u64,
    /// Belongs to the caravan and goes with it.
    pub caravan: bool,
    /// Where they came from and go back to.
    pub edge: Pos,
    #[serde(default)]
    pub stay_from: Option<u64>,
    #[serde(default)]
    pub told: bool,
    #[serde(default)]
    pub leaving: bool,
    #[serde(default)]
    pub missing: u32,
    /// The faction they belong to; a wanderer has none.
    #[serde(default)]
    pub faction: Option<u8>,
    /// A refugee or survivor the player sends home instead of letting them join.
    #[serde(default)]
    pub going_home: bool,
    /// Their clothes were taken.
    #[serde(default)]
    pub stripped: bool,
}

/// Whether a tavern visitor has stayed long enough to join free.
pub fn stay_done(g: &Guest, now: u64) -> bool {
    matches!(g.role, Role::Hireable { tavern: true, .. }) && g.stay_from.is_some_and(|s| now >= s + TAVERN_STAY)
}

/// The event schedule: when the next one rolls, and when each kind last fired.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EventState {
    pub next_at: u64,
    pub count: u32,
    pub last: BTreeMap<String, u64>,
}

/// A skill and level for a newcomer, from a roll.
fn skills(r: u64) -> (Work, u32) {
    (Work::ALL[(r % WORKS as u64) as usize], 2 + ((r >> 12) % 5) as u32)
}

/// Spawns a hireable person at `edge`.
pub fn hireable(camp: &Camp, w: &mut dyn World, now: u64, edge: Pos, caravan: bool, r: u64) -> Result<Guest, ()> {
    let (skill, level) = skills(r);
    let name = pick_name(camp, roll(r ^ 0x4817));
    let uuid = w.guest_spawn(&format!("{name} (looking for work)"), centre(edge)).map_err(|_| ())?;
    let fee = level * 8 + (r >> 20) as u32 % 6;
    let stay = if caravan { super::traders::STAY } else { STAY_MAX };
    let faction = camp.factions.pick_friendly(roll(r ^ 0xFAC), 1);
    Ok(Guest { uuid, name, role: Role::Hireable { skill, level, fee, tavern: !caravan }, arrived: now, leaves: now + stay, caravan, edge, faction, ..Guest::default() })
}

impl Camp {
    fn room(&self) -> bool {
        self.colonists.iter().filter(|c| c.prisoner.is_none()).count() < self.cap()
    }

    /// The colony's mood now: the mean of the colonists' moods.
    fn mean_mood(&self) -> i32 {
        let moods: Vec<i32> = self.colonists.iter().filter(|c| c.prisoner.is_none()).map(|c| c.mood).collect();
        if moods.is_empty() { 0 } else { moods.iter().sum::<i32>() / moods.len() as i32 }
    }

    /// A guest becomes a colonist with the skill they came with. `None` at the cap or when they are no hireling.
    pub fn join_guest(&mut self, uuid: u128, now: u64) -> Option<ColonistId> {
        let gi = self.trade.guests.iter().position(|g| g.uuid == uuid)?;
        let g = self.trade.guests[gi].clone();
        let (skill, level) = match g.role {
            Role::Hireable { skill, level, .. } | Role::Wanderer { skill, level } | Role::Refugee { skill, level, .. } | Role::Survivor { skill, level, .. } | Role::Settler { skill, level } => (skill, level),
            Role::Cured => return super::infected::hire(self, uuid, now),
            Role::Escort | Role::Messenger => return None,
        };
        let id = self.recruit(g.uuid, &g.name, now)?;
        self.trade.guests.remove(gi);
        if let Some(i) = self.index(id) {
            let c = &mut self.colonists[i];
            c.xp.0[skill.index()] = people::xp_for(level);
            c.hired = None;
            c.priorities.0[skill.index()] = 1;
            c.memory.record(now, EventKind::Welcomed);
        }
        self.rt.trade.renames.push((g.uuid, g.name));
        Some(id)
    }

    /// A guest or the lead trader died: the camp notes it. True when it was one of theirs.
    pub fn guest_lost(&mut self, uuid: u128) -> bool {
        if self.caravan_lost(uuid) {
            return true;
        }
        let Some(gi) = self.trade.guests.iter().position(|g| g.uuid == uuid) else { return false };
        let g = self.trade.guests.remove(gi);
        let note = match g.role {
            Role::Refugee { .. } => line!("message.foundry_settlements.refugee_killed", "%s the refugee was killed before they could find shelter.", g.name),
            Role::Survivor { .. } => line!("message.foundry_settlements.survivor_died", "%s the crash survivor died.", g.name),
            _ => line!("message.foundry_settlements.guest_killed", "%s was killed.", g.name),
        };
        self.rt.jail.notes.push(note);
        true
    }

    /// Orders the downed survivors to be taken to a cell instead of a bed (or back).
    pub fn set_survivor_capture(&mut self, capture: bool) -> usize {
        let mut n = 0;
        for g in self.trade.guests.iter_mut() {
            if let Role::Survivor { rescue: Rescue::Down, capture: c, .. } = &mut g.role {
                *c = capture;
                n += 1;
            }
        }
        n
    }

    /// A bed for a rescued survivor: a free hospital bed, else a bed nobody owns.
    fn survivor_bed(&self) -> Option<Pos> {
        let mut held: Vec<Pos> = self.colonists.iter().filter_map(|c| c.sickbed).collect();
        for g in &self.trade.guests {
            if let Role::Survivor { rescue: Rescue::Resting { bed, .. }, .. } = g.role {
                held.push(bed);
            }
        }
        if let Some(b) = self.hospital_beds().into_iter().find(|b| !held.contains(b)) {
            return Some(b);
        }
        let own: Vec<Pos> = self.colonists.iter().filter_map(|c| c.bed).collect();
        let hospital = self.hospital_beds();
        self.rt.beds.iter().copied().find(|b| !held.contains(b) && !own.contains(b) && !hospital.contains(b))
    }

    /// The random events: forced ones, then the schedule.
    pub(crate) fn events_step(&mut self, w: &mut dyn World, now: u64) {
        for (uuid, name) in std::mem::take(&mut self.rt.trade.renames) {
            w.guest_rename(uuid, &name);
        }
        for uuid in std::mem::take(&mut self.rt.trade.despawn) {
            w.guest_remove(uuid);
        }
        self.rescue_scan(w, now);
        if let Some(kind) = self.rt.trade.force_event.take() {
            self.begin_event(w, now, kind);
            return;
        }
        let seed = self.seed() ^ u64::from(self.trade.events.count).wrapping_mul(0x9E37);
        if self.trade.events.next_at == 0 {
            self.trade.events.next_at = now + FIRST_EVENT_DAY * DAY + roll(seed) % DAY;
            return;
        }
        if now < self.trade.events.next_at {
            return;
        }
        let eligible: Vec<Kind> = Kind::ALL.into_iter().filter(|k| self.event_ok(*k, now)).collect();
        if eligible.is_empty() {
            self.trade.events.next_at = now + DAY / 2;
            return;
        }
        let kind = eligible[(roll(seed ^ now) % eligible.len() as u64) as usize];
        if self.begin_event(w, now, kind) {
            self.trade.events.count += 1;
            self.trade.events.next_at = now + DAY + roll(seed ^ 0xE7) % (2 * DAY);
        }
    }

    /// Whether the event may fire now: its cooldown is over, nobody of its kind is still here, and there is room.
    pub fn event_ok(&self, kind: Kind, now: u64) -> bool {
        if self.trade.events.last.get(kind.key()).is_some_and(|t| now < t + kind.cooldown()) {
            return false;
        }
        let present = |f: &dyn Fn(&Role) -> bool| self.trade.guests.iter().any(|g| f(&g.role));
        match kind {
            Kind::Wanderer => self.room() && !present(&|r| matches!(r, Role::Wanderer { .. })),
            Kind::Refugee => self.room() && !present(&|r| matches!(r, Role::Refugee { .. })),
            Kind::Crash => (self.room() || !self.jail_cells().is_empty()) && !present(&|r| matches!(r, Role::Survivor { .. })),
            Kind::Visitor => self.tavern_spot().is_some() && self.room() && !present(&|r| matches!(r, Role::Hireable { tavern: true, .. })),
        }
    }

    /// Starts an event. False when there was no place to spawn (it is tried again at the next pass).
    pub fn begin_event(&mut self, w: &mut dyn World, now: u64, kind: Kind) -> bool {
        let seed = self.seed() ^ now.wrapping_mul(31) ^ (kind as u64);
        let Some(edge) = self.edge_spot(w, 0xE7E0 ^ (kind as u64) << 8) else { return false };
        let ok = match kind {
            Kind::Visitor => match hireable(self, w, now, edge, false, seed) {
                Ok(g) => {
                    let (name, spot) = (g.name.clone(), self.meeting_spot());
                    w.guest_walk(g.uuid, spot, 0.9);
                    self.trade.guests.push(g);
                    self.rt.jail.notes.push(line!("message.foundry_settlements.visitor_came", "%s came to the Tavern. Stay a day and they may join you free; or pay their fee with /foundry hire.", name));
                    true
                }
                Err(()) => false,
            },
            Kind::Wanderer => {
                let (skill, level) = skills(seed);
                let name = pick_name(self, roll(seed ^ 1));
                match w.guest_spawn(&format!("{name} (wanderer)"), centre(edge)) {
                    Ok(uuid) => {
                        w.guest_walk(uuid, self.meeting_spot(), 0.9);
                        self.rt.jail.notes.push(line!("message.foundry_settlements.wanderer_came", "%s, a level %s %s, wanders toward %s and wants to join.", name.clone(), level, skill.title_line(), self.name.clone()));
                        self.trade.guests.push(Guest { uuid, name, role: Role::Wanderer { skill, level }, arrived: now, leaves: now + STAY_MAX, edge, ..Guest::default() });
                        true
                    }
                    Err(_) => false,
                }
            }
            Kind::Refugee => {
                let (skill, level) = skills(seed);
                let name = pick_name(self, roll(seed ^ 2));
                match w.guest_spawn(&format!("{name} (refugee)"), centre(edge)) {
                    Ok(uuid) => {
                        // The raiders start a little behind them, farther out.
                        let (dx, dz) = ((edge[0] - self.center[0]) as f64, (edge[2] - self.center[2]) as f64);
                        let len = (dx * dx + dz * dz).sqrt().max(1.0);
                        let behind = [edge[0] + (dx / len * 14.0) as i32, edge[1], edge[2] + (dz / len * 14.0) as i32];
                        let at = super::traders::ground(w, behind[0], behind[2], edge[1]).unwrap_or(edge);
                        let n = w.spawn_raiders(at, 2 + (roll(seed ^ 3) % 3) as u32);
                        w.guest_walk(uuid, self.meeting_spot(), 1.3);
                        if n > 0 {
                            self.chronicle_add(super::chronicle::What::Raid, n.to_string(), now);
                        }
                        self.rt.jail.notes.push(line!("message.foundry_settlements.refugee_came", "%s is fleeing %s raiders toward %s! Shelter them and fight.", name.clone(), n, self.name.clone()));
                        let faction = self.factions.pick_friendly(roll(seed ^ 0xFAC), 1);
                        self.trade.guests.push(Guest { uuid, name, role: Role::Refugee { skill, level, sheltered: None }, arrived: now, leaves: now + 3 * DAY, edge, faction, ..Guest::default() });
                        true
                    }
                    Err(_) => false,
                }
            }
            Kind::Crash => {
                let (skill, level) = skills(seed);
                let name = pick_name(self, roll(seed ^ 4));
                match w.guest_spawn(&format!("{name} (crash survivor)"), centre(edge)) {
                    Ok(uuid) => {
                        self.rt.jail.notes.push(line!(
                            "message.foundry_settlements.crash_came",
                            "A transport pod crashed near %s %s %s: a survivor lies downed. Carry them to a hospital bed, or /foundry survivor capture.",
                            edge[0],
                            edge[1],
                            edge[2]
                        ));
                        let faction = self.factions.pick_friendly(roll(seed ^ 0xFAC), 1);
                        self.trade.guests.push(Guest { uuid, name, role: Role::Survivor { skill, level, rescue: Rescue::Down, capture: false }, arrived: now, leaves: now + DOWNED_FOR, edge, faction, ..Guest::default() });
                        true
                    }
                    Err(_) => false,
                }
            }
        };
        if ok {
            self.trade.events.last.insert(kind.key().to_owned(), now);
        }
        ok
    }

    /// The guests' rounds: arrival, shelter, stays, departures.
    pub(crate) fn guests_step(&mut self, w: &mut dyn World, now: u64) {
        let mut i = 0;
        while i < self.trade.guests.len() {
            let g = self.trade.guests[i].clone();
            let before = self.trade.guests.len();
            match self.guest_step(w, now, g) {
                Some(g) => {
                    if let Some(slot) = self.trade.guests.iter_mut().find(|s| s.uuid == g.uuid) {
                        *slot = g;
                    }
                    i += 1;
                }
                // Removed from the list by the step (joined or gone); never loop on a guest that stayed.
                None if self.trade.guests.len() >= before => i += 1,
                None => {}
            }
        }
    }

    fn guest_step(&mut self, w: &mut dyn World, now: u64, mut g: Guest) -> Option<Guest> {
        let drop_guest = |this: &mut Camp, w: &mut dyn World, uuid: u128| {
            w.guest_remove(uuid);
            this.trade.guests.retain(|x| x.uuid != uuid);
        };
        if g.caravan && self.trade.caravan.is_none() {
            drop_guest(self, w, g.uuid);
            return None;
        }
        if matches!(g.role, Role::Survivor { rescue: Rescue::Held, .. }) {
            return Some(g);
        }
        let never_leaves = matches!(g.role, Role::Settler { .. } | Role::Cured);
        let Some(pos) = w.guest_pos(g.uuid) else {
            if never_leaves {
                return Some(g);
            }
            g.missing += 1;
            if g.missing >= 60 {
                drop_guest(self, w, g.uuid);
                return None;
            }
            return Some(g);
        };
        g.missing = 0;
        if g.leaving && !never_leaves {
            if dist2(pos, g.edge) < 25.0 || now > g.leaves + 8_000 {
                drop_guest(self, w, g.uuid);
                return None;
            }
            w.guest_walk(g.uuid, g.edge, 1.0);
            return Some(g);
        }
        let spot = self.meeting_spot();
        match g.role.clone() {
            Role::Escort => self.walk_with_caravan(w, &g, 1),
            Role::Hireable { tavern, .. } => {
                if tavern {
                    if now >= g.leaves {
                        self.rt.jail.notes.push(line!("message.foundry_settlements.visitor_left", "%s left the Tavern.", g.name.clone()));
                        g.leaving = true;
                    } else {
                        w.guest_walk(g.uuid, spot, 0.8);
                        if g.stay_from.is_none() && dist2(pos, spot) < THERE2 {
                            g.stay_from = Some(now);
                        }
                        if stay_done(&g, now) && !g.told {
                            g.told = true;
                            self.rt.jail.notes.push(line!("message.foundry_settlements.visitor_ready", "%s has stayed a day and would join you free: /foundry hire.", g.name.clone()));
                        }
                    }
                } else {
                    self.walk_with_caravan(w, &g, 2);
                }
            }
            Role::Wanderer { .. } => {
                if now >= g.leaves {
                    g.leaving = true;
                } else if dist2(pos, spot) < THERE2 {
                    match self.join_guest(g.uuid, now) {
                        Some(_) => {
                            self.rt.jail.notes.push(line!("message.foundry_settlements.wanderer_joined", "%s joined the camp.", g.name.clone()));
                            return None;
                        }
                        None => {
                            self.rt.jail.notes.push(line!("message.foundry_settlements.wanderer_full", "%s found the camp full and moved on.", g.name.clone()));
                            g.leaving = true;
                        }
                    }
                } else {
                    w.guest_walk(g.uuid, spot, 0.9);
                }
            }
            Role::Refugee { skill, level, sheltered } => {
                let hostile = w.creatures(block_of(pos), 28).iter().filter(|c| self.is_threat(c)).count();
                if now >= g.leaves && sheltered.is_none() {
                    g.leaving = true;
                } else if let Some(since) = sheltered {
                    if now >= since + SHELTER_FOR {
                        if g.going_home {
                            self.returned_home(&mut g, now);
                        } else if self.join_guest(g.uuid, now).is_some() {
                            self.rt.jail.notes.push(line!("message.foundry_settlements.refugee_joined", "%s thanks the camp for the shelter and joined it.", g.name.clone()));
                            return None;
                        } else {
                            self.rt.jail.notes.push(line!("message.foundry_settlements.refugee_full", "%s is grateful, but the camp is full: they move on.", g.name.clone()));
                            self.returned_home(&mut g, now);
                        }
                    }
                } else if dist2(pos, spot) < THERE2 && hostile == 0 {
                    g.role = Role::Refugee { skill, level, sheltered: Some(now) };
                    self.rt.jail.notes.push(line!("message.foundry_settlements.refugee_safe", "%s is safe in the camp.", g.name.clone()));
                } else {
                    w.guest_walk(g.uuid, spot, 1.2);
                }
            }
            Role::Survivor { skill, level, rescue, capture } => match rescue {
                Rescue::Down => {
                    if now >= g.leaves {
                        self.rt.jail.notes.push(line!("message.foundry_settlements.survivor_died", "%s the crash survivor died.", g.name.clone()));
                        drop_guest(self, w, g.uuid);
                        return None;
                    }
                }
                Rescue::Carried => {
                    // Whoever carries them lost the duty: back on the ground.
                    let carried = self.colonists.iter().any(|c| matches!(c.duty, Some(Duty::Rescue { guest, .. }) if guest == g.uuid));
                    if !carried {
                        g.role = Role::Survivor { skill, level, rescue: Rescue::Down, capture };
                    }
                }
                Rescue::Held => {}
                Rescue::Resting { since, bed } => {
                    if dist2(pos, bed) > 4.0 {
                        w.guest_place(g.uuid, [f64::from(bed[0]) + 0.5, f64::from(bed[1]) + 0.6, f64::from(bed[2]) + 0.5]);
                    }
                    if now >= since + HEAL_FOR {
                        let joins = !g.going_home && prison::recruit_roll(self.seed(), (g.uuid as u64) ^ ((g.uuid >> 64) as u64), self.mean_mood().max(0) + 30, self.colonists.len() as u32, false);
                        if let Some(id) = joins.then(|| self.join_guest(g.uuid, now)).flatten() {
                            // B-4: the survivor who was carried to a bed and healed feels "Rescued".
                            self.on_colonist_rescued(id, now);
                            self.rt.jail.notes.push(line!("message.foundry_settlements.survivor_joined", "%s has healed and asks to stay: they joined the camp.", g.name.clone()));
                            return None;
                        }
                        self.rt.jail.notes.push(line!("message.foundry_settlements.survivor_left", "%s has healed, thanks the camp and moves on.", g.name.clone()));
                        self.returned_home(&mut g, now);
                        g.leaves = now;
                    }
                }
            },
            Role::Settler { .. } => {}
            Role::Cured => {
                if !super::claims::Claim::of(self).holds(block_of(pos)) {
                    w.guest_walk(g.uuid, self.hall.unwrap_or(self.center), 0.9);
                }
            }
            // KIDNAP K7b (begin)
            Role::Messenger => {
                let target = self.hall.unwrap_or(self.center);
                if dist2(pos, target) > THERE2 {
                    w.guest_walk(g.uuid, target, 1.0);
                }
            }
            // KIDNAP K7b (end)
        }
        Some(g)
    }

    /// A rescued guest walks home healthy: its faction is grateful.
    fn returned_home(&mut self, g: &mut Guest, now: u64) {
        g.leaving = true;
        let Some(id) = g.faction else { return };
        if self.factions.record(id, Why::RescuedReturned, now).delta > 0.0 {
            let name = self.factions.get(id).map(|f| f.name.clone()).unwrap_or_default();
            self.rt.jail.notes.push(line!("message.foundry_settlements.returned_home", "%s is grateful that %s came home safe.", name, g.name.clone()));
        }
    }

    /// Refugees and survivors here now are sent home once safe or healed, instead of joining. How many.
    pub fn send_home(&mut self) -> usize {
        let mut n = 0;
        for g in self.trade.guests.iter_mut().filter(|g| !g.leaving && matches!(g.role, Role::Refugee { .. } | Role::Survivor { .. })) {
            g.going_home = true;
            n += 1;
        }
        n
    }

    /// An escort or caravan hireling stands near the trader, or follows them out.
    fn walk_with_caravan(&self, w: &mut dyn World, g: &Guest, k: i32) {
        let Some(car) = self.trade.caravan.as_ref() else { return };
        if car.departing {
            w.guest_walk(g.uuid, car.edge, 1.0);
        } else {
            w.guest_walk(g.uuid, [car.spot[0] + k, car.spot[1], car.spot[2] + 1], 0.9);
        }
    }

    /// Sends the nearest free colonist (a doctor first) to a downed survivor, when a bed or cell waits for them.
    fn rescue_scan(&mut self, w: &mut dyn World, now: u64) {
        let downed: Vec<(u128, String, bool)> = self
            .trade
            .guests
            .iter()
            .filter_map(|g| match g.role {
                Role::Survivor { rescue: Rescue::Down, capture, .. } => Some((g.uuid, g.name.clone(), capture)),
                _ => None,
            })
            .collect();
        for (uuid, name, capture) in downed {
            if self.colonists.iter().any(|c| matches!(c.duty, Some(Duty::Rescue { guest, .. }) if guest == uuid)) {
                continue;
            }
            let Some(at) = w.guest_pos(uuid).map(block_of) else { continue };
            let cells = self.jail_cells();
            let dest = if capture { self.free_cot(&cells) } else { self.survivor_bed() };
            if dest.is_none() {
                if let Some(g) = self.trade.guests.iter_mut().find(|g| g.uuid == uuid).filter(|g| !g.told) {
                    g.told = true;
                    let note = if capture {
                        line!("message.foundry_settlements.survivor_no_cell", "No free prison cell for %s.", name)
                    } else {
                        line!("message.foundry_settlements.survivor_no_bed", "No free bed for %s: build a hospital bed.", name)
                    };
                    self.rt.jail.notes.push(note);
                }
                continue;
            }
            let pick = (0..self.colonists.len())
                .filter(|&i| {
                    let c = &self.colonists[i];
                    c.prisoner.is_none() && c.duty.is_none() && c.leaving.is_none() && !c.asleep && !c.sick
                })
                .filter_map(|i| Some((i, dist2(w.colonist_pos(self.colonists[i].id)?, at))))
                .filter(|(_, d)| *d < 60.0 * 60.0)
                .min_by(|a, b| {
                    let doc = |i: usize| !(self.colonists[i].hired == Some(Work::Doctor) || self.colonists[i].priorities.get(Work::Doctor).is_some());
                    (doc(a.0), a.1).partial_cmp(&(doc(b.0), b.1)).unwrap_or(std::cmp::Ordering::Equal)
                });
            let Some((i, _)) = pick else { continue };
            self.abort(i);
            self.colonists[i].duty = Some(Duty::Rescue { guest: uuid, since: now });
            self.colonists[i].status = line!("status.foundry_settlements.rescuing", "Rescuing %s", name);
        }
    }

    /// A colonist's rescue: walk to the survivor, carry them to the bed (or cell), lay them down.
    pub(crate) fn rescue_round(&mut self, w: &mut dyn World, i: usize, now: u64, guest: u128, since: u64, pos: Option<[f64; 3]>) -> (bool, Option<Duty>) {
        let id = self.colonists[i].id;
        let keep = Some(Duty::Rescue { guest, since });
        let (Some(pos), Some(gi)) = (pos, self.trade.guests.iter().position(|g| g.uuid == guest)) else { return (true, None) };
        let Role::Survivor { skill, level, rescue, capture } = self.trade.guests[gi].role.clone() else { return (true, None) };
        let set = |this: &mut Camp, r: Rescue| this.trade.guests[gi].role = Role::Survivor { skill, level, rescue: r, capture };
        if now > since + CARRY_TIMEOUT {
            set(self, Rescue::Down);
            return (true, None);
        }
        match rescue {
            Rescue::Down => {
                let Some(at) = w.guest_pos(guest) else { return (true, None) };
                if dist2(pos, block_of(at)) > NEAR2 {
                    w.walk_to(id, block_of(at), 1.1);
                    return (false, keep);
                }
                set(self, Rescue::Carried);
                (false, keep)
            }
            Rescue::Carried => {
                let cells = self.jail_cells();
                let dest = if capture { self.free_cot(&cells) } else { self.survivor_bed() };
                let Some(dest) = dest else {
                    set(self, Rescue::Down);
                    return (true, None);
                };
                w.guest_place(guest, [pos[0], pos[1] + 0.1, pos[2]]);
                if dist2(pos, dest) > NEAR2 {
                    w.walk_to(id, dest, 1.0);
                    return (false, keep);
                }
                if capture {
                    self.jail_survivor(w, guest, dest, now);
                } else {
                    self.rest_survivor(w, guest, dest, now);
                }
                (true, None)
            }
            Rescue::Held | Rescue::Resting { .. } => (true, None),
        }
    }

    /// To the cell as a captive: the prison takes over.
    pub(crate) fn jail_survivor(&mut self, w: &mut dyn World, guest: u128, cot: Pos, now: u64) {
        let Some(gi) = self.trade.guests.iter().position(|g| g.uuid == guest) else { return };
        w.guest_remove(guest);
        let gone = self.trade.guests.remove(gi);
        let (name, faction) = (gone.name, gone.faction);
        match w.jail(&name, cot) {
            Ok(uuid) => {
                self.add_guest_prisoner(uuid, &name, faction, cot, now);
                self.rt.jail.notes.push(line!("message.foundry_settlements.survivor_jailed", "%s was locked in a cell.", name));
            }
            Err(_) => self.rt.jail.notes.push(line!("message.foundry_settlements.survivor_lost", "%s slipped away.", name)),
        }
    }

    pub(crate) fn rest_survivor(&mut self, w: &mut dyn World, guest: u128, bed: Pos, now: u64) {
        let Some(g) = self.trade.guests.iter_mut().find(|g| g.uuid == guest) else { return };
        let Role::Survivor { rescue, .. } = &mut g.role else { return };
        *rescue = Rescue::Resting { since: now, bed };
        g.leaves = now + HEAL_FOR + DAY;
        let name = g.name.clone();
        w.guest_place(guest, [f64::from(bed[0]) + 0.5, f64::from(bed[1]) + 0.6, f64::from(bed[2]) + 0.5]);
        self.rt.jail.notes.push(line!("message.foundry_settlements.survivor_resting", "%s lies in a bed and is healing.", name));
    }
}

/// The line for a kind's debug name list.
pub fn kinds_line() -> Line {
    Line::lit(Kind::ALL.iter().map(|k| k.key()).collect::<Vec<_>>().join(", "))
}
