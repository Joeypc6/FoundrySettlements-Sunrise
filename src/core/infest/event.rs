//! I2: infestation event scheduling and deep-mining rolls (specs/INFESTATION.md 2).

use super::{HIVE_BLOCK, INSECTS, InfestState, Settings, Site, SiteKind};
use super::hive::spread_clear;
use super::insects::pick_kind;
use crate::core::body::Rng;
use crate::core::camp::Camp;
use crate::core::chronicle::What;
use crate::core::thoughts::DAY;
use crate::core::{BlockView, Line, Pos, World};
use crate::line;
use std::cell::RefCell;
use std::collections::HashMap;

pub const CHANCE: f32 = 0.35;
/// Candidate cells a search looks at in one tick.
pub const CELLS_PER_TICK: usize = 64;
/// Ticks a search looks for its first cell before it gives up.
pub const SEARCH_BATCHES: u32 = 64;
/// Cells a tick reads for standing room before its other candidates wait for the next.
pub const STANDABLE_PER_TICK: usize = 2048;
/// Guards each hive starts with.
pub const GUARDS: usize = 2;
const GUARD_RADIUS: i32 = 2;
pub const CLUSTER_RADIUS: i32 = 6;
pub const MINING_COOLDOWN: u64 = 5 * DAY;
const WAKE_MIN: u64 = 3;
const WAKE_MAX: u64 = 6;

/// Remembers each cell's answer for one tick.
pub struct Cache<F> {
    read: F,
    seen: RefCell<HashMap<Pos, bool>>,
}

impl<F: Fn(Pos) -> bool> Cache<F> {
    pub fn new(read: F) -> Self {
        Cache { read, seen: RefCell::default() }
    }

    pub fn get(&self, p: Pos) -> bool {
        if let Some(&known) = self.seen.borrow().get(&p) {
            return known;
        }
        let answer = (self.read)(p);
        self.seen.borrow_mut().insert(p, answer);
        answer
    }

    pub fn spent(&self) -> bool {
        self.seen.borrow().len() >= STANDABLE_PER_TICK
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Off,
    Peaceful,
    Raid,
    Full,
    NoInsects,
    Busy,
}

impl Refusal {
    pub fn line(self) -> Line {
        match self {
            Refusal::Off => line!("message.foundry_settlements.infest_off", "Infestations are switched off."),
            Refusal::Peaceful => line!("message.foundry_settlements.infest_peaceful", "There are no infestations on peaceful."),
            Refusal::Raid => line!("message.foundry_settlements.infest_raid", "No infestation during a raid."),
            Refusal::Full => line!("message.foundry_settlements.infest_full", "The colony already has the most hives."),
            Refusal::NoInsects => line!("message.foundry_settlements.infest_no_insects", "Every hive insect is switched off."),
            Refusal::Busy => line!("message.foundry_settlements.infest_busy", "An infestation search is already under way."),
        }
    }
}

pub fn hive_count(raid_level: u32) -> usize {
    (1 + raid_level / 150).min(6) as usize
}

pub fn standing_hives(camp: &Camp) -> usize {
    camp.infest_sites.iter().filter(|s| s.kind == SiteKind::Hive).count()
}

/// What stops an event, forced or not.
pub fn blocked(camp: &Camp, peaceful: bool, raid_active: bool, spawns: &dyn Fn(&str) -> bool, rules: &Settings) -> Option<Refusal> {
    if !rules.enabled { Some(Refusal::Off) }
    else if !INSECTS.iter().any(|k| spawns(k)) { Some(Refusal::NoInsects) }
    else if peaceful { Some(Refusal::Peaceful) }
    else if raid_active { Some(Refusal::Raid) }
    else if standing_hives(camp) >= rules.max_hives.max(0) as usize { Some(Refusal::Full) }
    else { None }
}

pub fn can_start(camp: &Camp, day: u64, peaceful: bool, raid_active: bool, rules: &Settings) -> bool {
    let cooled = camp.infest.outbreaks == 0 || day >= camp.infest.last_outbreak / DAY + rules.days.max(0) as u64;
    // The adapter checks the insects' spawn switches before it searches.
    blocked(camp, peaceful, raid_active, &|_| true, rules).is_none() && day >= rules.first_day.max(0) as u64 && cooled
}

/// `roll` is uniform; only its value modulo 1000 counts.
pub fn mining_triggered(y: i32, now: u64, last_mining: u64, rules: &Settings, roll: u32) -> bool {
    rules.enabled
        && y < 0
        && (last_mining == 0 || now >= last_mining.saturating_add(MINING_COOLDOWN))
        && roll % 1000 < rules.mining_permille.clamp(0, 100) as u32
}

fn is_rock(id: &str) -> bool {
    let Some(id) = id.strip_prefix("minecraft:") else { return false };
    matches!(id, "stone" | "granite" | "diorite" | "andesite" | "tuff" | "deepslate") || id.ends_with("_ore")
}

/// A miner broke `block` at `pos`: may queue 3-6 insects without a hive.
pub fn mined(camp: &mut Camp, pos: Pos, block: &str, now: u64, peaceful: bool) {
    if peaceful || !is_rock(block) {
        return;
    }
    let seed = pos.iter().fold(camp.owner as u64 ^ now, |s, &v| s.wrapping_mul(0x0100_0000_01B3) ^ v as u64);
    let mut rng = Rng::new(seed);
    let roll = (rng.next_u64() % 1000) as u32;
    if !mining_triggered(pos[1], now, camp.infest.last_mining, &camp.rt.infest_rules, roll) {
        return;
    }
    camp.infest.last_mining = now.max(1);
    camp.infest.wake = Some((pos, (WAKE_MIN + rng.next_u64() % (WAKE_MAX - WAKE_MIN + 1)) as u32));
}

/// Drops hive sites whose block is gone and returns them.
pub fn prune_hives(camp: &mut Camp, gone: impl Fn(Pos) -> bool) -> Vec<Site> {
    let mut removed = Vec::new();
    camp.infest_sites.retain(|s| {
        let lost = s.kind == SiteKind::Hive && gone(s.pos);
        if lost {
            removed.push(s.clone());
        }
        !lost
    });
    removed
}

/// What a lost hive of `outbreak` releases: `None` for nothing, else whether the outbreak still has a hive.
pub fn avengers(camp: &Camp, outbreak: u32, alive: usize, peaceful: bool, rules: &Settings) -> Option<bool> {
    let stands = || camp.infest_sites.iter().any(|s| s.kind == SiteKind::Hive && s.outbreak.unwrap_or(0) == outbreak);
    (rules.enabled && !peaceful && alive == 0).then(stands)
}

/// Lists a hive block the colony has no site for; true when it was new.
pub fn track_hive(camp: &mut Camp, pos: Pos, outbreak: u32) -> bool {
    camp.infest.note_hive(outbreak, pos);
    if camp.infest_sites.iter().any(|s| s.kind == SiteKind::Hive && s.pos == pos) {
        return false;
    }
    let id = super::sites::next_id(camp);
    camp.infest_sites.push(Site { id, kind: SiteKind::Hive, pos, outbreak: (outbreak != 0).then_some(outbreak), ..Default::default() });
    true
}

pub(crate) fn hive_gone(w: &dyn World, pos: Pos) -> bool {
    match w.block(pos) {
        BlockView::Unloaded => false,
        view => view.id() != Some(HIVE_BLOCK),
    }
}

/// The once-a-day roll: a success asks the adapter to search for a spot.
pub fn daily(camp: &mut Camp, now: u64, peaceful: bool, rules: &Settings) {
    let day = now / DAY;
    if camp.infest.checked_day == day + 1 {
        return;
    }
    camp.infest.checked_day = day + 1;
    if camp.infest.search_left > 0 {
        return;
    }
    let owner = camp.owner as u64 ^ (camp.owner >> 64) as u64;
    let due = can_start(camp, day, peaceful, camp.raids.active.is_some(), rules)
        && Rng::new(owner ^ day.wrapping_mul(0xD6E8_FEB8_6659_FD93)).chance(CHANCE);
    if due {
        camp.infest.search = Search::default();
        camp.infest.search_left = SEARCH_BATCHES;
    }
}

/// A running spot search; not saved, so a reload starts it afresh.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    /// The player who forced it.
    pub by: Option<u128>,
    hives: Vec<Pos>,
    pool: Vec<Pos>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    Searching,
    Found(Vec<Pos>),
    Failed,
}

/// Starts a forced search; one at a time.
pub fn begin(camp: &mut Camp, by: u128) -> Result<(), Refusal> {
    if camp.infest.search_left > 0 {
        return Err(Refusal::Busy);
    }
    camp.infest.search = Search { by: Some(by), ..Default::default() };
    camp.infest.search_left = SEARCH_BATCHES;
    Ok(())
}

pub fn finish(infest: &mut InfestState) -> Option<u128> {
    infest.search_left = 0;
    std::mem::take(&mut infest.search).by
}

/// One tick: first a drawn cell, then up to `count - 1` more within 6 of it, no two touching.
/// `weight` is 0 for a cell that cannot hold a hive next to those already chosen; `spent` ends a tick early.
pub fn advance(infest: &mut InfestState, count: usize, rng: &mut Rng, draw: &mut dyn FnMut(&mut Rng) -> Pos, weight: &mut dyn FnMut(Pos, &[Pos]) -> f32, spent: &dyn Fn() -> bool) -> Progress {
    let search = &mut infest.search;
    if search.hives.is_empty() {
        let (mut total, mut chosen) = (0.0, None);
        for looked in 0..CELLS_PER_TICK {
            if looked > 0 && spent() {
                break;
            }
            let p = draw(rng);
            let w = weight(p, &[]);
            total += w;
            if w > 0.0 && rng.f32() < w / total {
                chosen = Some(p);
            }
        }
        let Some(first) = chosen else {
            infest.search_left = infest.search_left.saturating_sub(1);
            return if infest.search_left == 0 { Progress::Failed } else { Progress::Searching };
        };
        search.hives.push(first);
        let r = CLUSTER_RADIUS;
        search.pool = (-r..=r)
            .flat_map(|x| (-r..=r).flat_map(move |y| (-r..=r).map(move |z| [x, y, z])))
            .filter(|d| *d != [0; 3] && d.iter().map(|v| v * v).sum::<i32>() <= r * r)
            .map(|d| [first[0] + d[0], first[1] + d[1], first[2] + d[2]])
            .collect();
    } else {
        for looked in 0..CELLS_PER_TICK {
            if search.hives.len() >= count || search.pool.is_empty() || (looked > 0 && spent()) {
                break;
            }
            let p = search.pool.swap_remove(rng.next_u64() as usize % search.pool.len());
            if spread_clear(p, &search.hives) && weight(p, &search.hives) > 0.0 {
                search.hives.push(p);
            }
        }
    }
    if search.hives.len() >= count || search.pool.is_empty() {
        Progress::Found(search.hives.clone())
    } else {
        Progress::Searching
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guard {
    pub kind: &'static str,
    /// The cell it stands in; a spider's 2x2 floor starts here.
    pub cell: Pos,
}

/// The lowest corner of a 2x2 floor of `ok` cells that holds `p`.
pub fn wide_corner(p: Pos, ok: &dyn Fn(Pos) -> bool) -> Option<Pos> {
    (0..=1)
        .flat_map(|x| (0..=1).map(move |z| [p[0] - x, p[1], p[2] - z]))
        .find(|c| square(*c).into_iter().all(ok))
}

fn square(c: Pos) -> [Pos; 4] {
    [c, [c[0] + 1, c[1], c[2]], [c[0], c[1], c[2] + 1], [c[0] + 1, c[1], c[2] + 1]]
}

/// Up to `count` insects on free floor around `centre`; `taken` cells stay free of them and grow by theirs.
pub fn plan_spawns(centre: Pos, count: usize, first: usize, taken: &mut Vec<Pos>, allowed: &dyn Fn(&str) -> bool, standable: &dyn Fn(Pos) -> bool) -> Vec<Guard> {
    let r = GUARD_RADIUS;
    let mut offsets: Vec<Pos> = (-r..=r).flat_map(|x| (-1..=1).flat_map(move |y| (-r..=r).map(move |z| [x, y, z]))).collect();
    offsets.sort_by_key(|d| d.iter().map(|v| v * v).sum::<i32>());
    let mut guards = Vec::new();
    for index in first..first + count {
        let near = offsets.iter().map(|d| [centre[0] + d[0], centre[1] + d[1], centre[2] + d[2]]);
        let free = |p: Pos| !taken.contains(&p) && standable(p);
        let corner = near.clone().find_map(|p| wide_corner(p, &free));
        let Some(kind) = pick_kind(corner.is_some(), index, allowed) else { break };
        let guard = match corner.filter(|_| kind == INSECTS[0]) {
            Some(cell) => {
                taken.extend(square(cell));
                Guard { kind, cell }
            }
            None => {
                let Some(cell) = near.clone().find(|&p| free(p)) else { break };
                taken.push(cell);
                Guard { kind, cell }
            }
        };
        guards.push(guard);
    }
    guards
}

/// Room for every hive's guards, none sharing floor with a hive or each other; all or nothing.
pub fn plan_guards(hives: &[Pos], allowed: &dyn Fn(&str) -> bool, standable: &dyn Fn(Pos) -> bool) -> Option<Vec<Guard>> {
    let mut taken = hives.to_vec();
    let mut guards = Vec::new();
    for (i, &hive) in hives.iter().enumerate() {
        let pair = plan_spawns(hive, GUARDS, i * GUARDS, &mut taken, allowed, standable);
        if pair.len() < GUARDS {
            return None;
        }
        guards.extend(pair);
    }
    Some(guards)
}

/// Books a placed outbreak and returns its number.
pub fn record_outbreak(camp: &mut Camp, hives: &[Pos], now: u64) -> u32 {
    camp.infest.outbreaks += 1;
    camp.infest.last_outbreak = now;
    finish(&mut camp.infest);
    let outbreak = camp.infest.outbreaks;
    for &pos in hives {
        camp.infest.note_hive(outbreak, pos);
        let id = super::sites::next_id(camp);
        camp.infest_sites.push(Site { id, kind: SiteKind::Hive, pos, outbreak: Some(outbreak), ..Default::default() });
    }
    camp.chronicle_add(What::Infestation, hives.len().to_string(), now);
    outbreak
}

pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    if !camp.has_free_colonist() || camp.infest.checked_day == now / DAY + 1 {
        return;
    }
    let rules = camp.rt.infest_rules;
    daily(camp, now, w.peaceful(), &rules);
}
