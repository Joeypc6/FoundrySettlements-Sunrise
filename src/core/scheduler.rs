//! SCALE2 (#865): many settlements on one server.
//!
//! - Periodic passes of different settlements are spread over different ticks ([`due`], [`mark`]).
//! - Each settlement has caps on what it may keep in the world and on what may threaten it at once
//!   ([`Cap`]): the server's rules, or an operator's own number for one settlement.
//! - [`Perf`] counts what each subsystem and each settlement costs, for `/foundry perf`.

use super::camp::Camp;
use super::rules::Rules;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Instant;

/// The tick, of every `every`, on which settlement `id` has its turn. Neighbouring ids get neighbouring ticks.
pub fn bucket(id: u32, every: u64) -> u64 {
    u64::from(id) % every.max(1)
}

/// Whether settlement `id` has its turn at `now`: once in every `every` ticks.
pub fn due(now: u64, every: u64, id: u32) -> bool {
    now % every.max(1) == bucket(id, every)
}

/// A settlement's passes with a "last done" stamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    Threats,
    Plan,
    Dispatch,
    Social,
    Modules,
    Trade,
    Wealth,
    Bills,
    Ark,
}

/// The stamp a pass run at `now` leaves: settlement `id`'s latest turn. The next pass then falls on a turn, so
/// it comes after at most `every` ticks, never later. Without an `id` (a camp no world has numbered) it is `now`.
pub fn mark(now: u64, every: u64, id: Option<u32>, pass: Pass) -> u64 {
    let Some(id) = id else { return now };
    let every = every.max(1);
    // The passes of one settlement keep out of each other's ticks too.
    let turn = bucket(id.wrapping_add(pass as u32 * 7), every);
    now.checked_sub((now % every + every - turn) % every).unwrap_or(now)
}

/// What is limited per settlement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cap {
    Turrets,
    Raiders,
    Sieges,
    /// Raids, sieges, camps, infestations and the like at once.
    Threats,
    Quests,
}

impl Cap {
    pub const ALL: [Cap; 5] = [Cap::Turrets, Cap::Raiders, Cap::Sieges, Cap::Threats, Cap::Quests];

    /// The lowest and highest number an operator may set (the server rules' own bounds).
    pub fn bounds(self) -> (u32, u32) {
        match self {
            Cap::Turrets => (0, 500),
            Cap::Raiders => (6, 80),
            // A settlement holds one siege camp at a time, so this switches them on and off.
            Cap::Sieges => (0, 1),
            Cap::Threats | Cap::Quests => (0, 20),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Cap::Turrets => "turrets",
            Cap::Raiders => "raiders",
            Cap::Sieges => "sieges",
            Cap::Threats => "threats",
            Cap::Quests => "quests",
        }
    }

    pub fn parse(s: &str) -> Option<Cap> {
        Cap::ALL.into_iter().find(|c| c.key().eq_ignore_ascii_case(s.trim()))
    }

    fn of_rules(self, r: &Rules) -> i32 {
        match self {
            Cap::Turrets => r.cap_turrets,
            Cap::Raiders => r.raid_max_raiders,
            Cap::Sieges => r.cap_sieges,
            Cap::Threats => r.cap_threats,
            Cap::Quests => r.cap_quests,
        }
    }
}

/// An operator's own numbers for one settlement, saved with it.
pub type CapOverrides = BTreeMap<Cap, u32>;

impl Camp {
    pub fn cap_of(&self, cap: Cap) -> u32 {
        self.caps.get(&cap).copied().unwrap_or_else(|| cap.of_rules(&self.rt.rules).max(0) as u32)
    }

    /// `None` goes back to the server's rule.
    pub fn set_cap(&mut self, cap: Cap, n: Option<u32>) {
        let (min, max) = cap.bounds();
        match n {
            Some(n) => self.caps.insert(cap, n.clamp(min, max)),
            None => self.caps.remove(&cap),
        };
    }

    /// Whether one more of `cap` fits beside `present`.
    pub fn has_room(&self, cap: Cap, present: usize) -> bool {
        (present as u64) < u64::from(self.cap_of(cap))
    }

    /// What threatens the settlement now, camps still being placed included.
    pub fn active_threats(&self) -> usize {
        let e = &self.trade.events;
        [
            self.raids.active.is_some(),
            e.siege.is_some(),
            e.bandit.is_some(),
            e.war_machine.is_some(),
            e.curse.is_some(),
            e.fortress.is_some(),
            self.infest_sites.iter().any(|s| s.kind == super::infest::SiteKind::Hive),
            !self.mob_events.active.is_empty(),
        ]
        .into_iter()
        .filter(|on| *on)
        .count()
            + self.trade.events.structures.iter().filter(|p| !matches!(p.then, super::event_structures::Then::Nothing)).count()
    }
}

/// The parts of the mod's tick that are timed apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Threats, reach, defence, animals and mobs of the camp.
    Watch,
    Plan,
    /// Bodies, stores and corpses.
    Upkeep,
    Colonists,
    Dispatch,
    Social,
    /// Traders, guests, events, modules and research.
    Events,
    Raids,
    /// Fire, filth, damage and infestation inside the camp.
    Hazards,
    /// The passes over the whole world.
    Animals,
    Infestations,
    Mobs,
    Power,
    /// Everything else.
    Other,
}

pub const PARTS: usize = 14;

impl Part {
    pub const ALL: [Part; PARTS] = [
        Part::Watch,
        Part::Plan,
        Part::Upkeep,
        Part::Colonists,
        Part::Dispatch,
        Part::Social,
        Part::Events,
        Part::Raids,
        Part::Hazards,
        Part::Animals,
        Part::Infestations,
        Part::Mobs,
        Part::Power,
        Part::Other,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Part::Watch => "watch",
            Part::Plan => "plan",
            Part::Upkeep => "upkeep",
            Part::Colonists => "colonists",
            Part::Dispatch => "dispatch",
            Part::Social => "social",
            Part::Events => "events",
            Part::Raids => "raids",
            Part::Hazards => "hazards",
            Part::Animals => "animals",
            Part::Infestations => "infestations",
            Part::Mobs => "mobs",
            Part::Power => "power",
            Part::Other => "other",
        }
    }
}

/// Nanoseconds spent per [`Part`].
pub type Spent = [u64; PARTS];

/// A stopwatch that books each lap to a part.
#[derive(Clone, Debug)]
pub struct Laps {
    at: Instant,
    pub spent: Spent,
}

impl Laps {
    pub fn start() -> Laps {
        Laps { at: Instant::now(), spent: [0; PARTS] }
    }

    /// Books the time since the last lap to `part`.
    pub fn lap(&mut self, part: Part) {
        let now = Instant::now();
        self.spent[part as usize] += now.duration_since(self.at).as_nanos() as u64;
        self.at = now;
    }

    /// Takes over what another stopwatch measured since the last lap.
    pub fn take_over(&mut self, spent: &Spent) {
        for (sum, ns) in self.spent.iter_mut().zip(spent) {
            *sum += ns;
        }
        self.at = Instant::now();
    }
}

/// Ticks one report covers.
pub const WINDOW: u64 = 200;
/// What a whole server tick may take at 20 ticks a second, in nanoseconds.
pub const TICK_BUDGET: u64 = 50_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub total: u64,
    pub worst: u64,
}

impl Cost {
    fn add(&mut self, ns: u64) {
        self.total += ns;
        self.worst = self.worst.max(ns);
    }
}

/// What one window of ticks cost.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub ticks: u64,
    pub tick: Cost,
    /// Ticks in which the mod alone took longer than [`TICK_BUDGET`].
    pub over_budget: u64,
    pub parts: [Cost; PARTS],
    /// By `Camp::colony_id`.
    pub settlements: BTreeMap<u32, Cost>,
}

impl Report {
    pub fn average(&self, cost: Cost) -> u64 {
        cost.total / self.ticks.max(1)
    }
}

/// The running window and the last full one.
#[derive(Clone, Debug, Default)]
pub struct Perf {
    current: Report,
    last: Option<Report>,
}

impl Perf {
    pub fn settlement(&mut self, id: u32, spent: &Spent) {
        self.current.settlements.entry(id).or_default().add(spent.iter().sum());
    }

    /// Ends a tick that cost `spent` in all.
    pub fn end_tick(&mut self, spent: &Spent) {
        let r = &mut self.current;
        for (cost, ns) in r.parts.iter_mut().zip(spent) {
            cost.add(*ns);
        }
        let total: u64 = spent.iter().sum();
        r.tick.add(total);
        r.over_budget += u64::from(total > TICK_BUDGET);
        r.ticks += 1;
        if r.ticks >= WINDOW {
            self.last = Some(std::mem::take(r));
        }
    }

    /// The last full window, or the running one before there is any.
    pub fn report(&self) -> &Report {
        self.last.as_ref().unwrap_or(&self.current)
    }
}
