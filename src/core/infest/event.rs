//! I2: infestation event scheduling and deep-mining rolls (specs/INFESTATION.md 2).

use super::{HIVE_BLOCK, INSECTS, Settings, Site, SiteKind};
use crate::core::body::Rng;
use crate::core::camp::Camp;
use crate::core::chronicle::What;
use crate::core::thoughts::DAY;
use crate::core::{BlockView, Line, Pos, World};
use crate::line;

pub const CHANCE: f32 = 0.35;
/// Ticks of 64 sampled cells a due event searches before it gives up.
pub const SEARCH_BATCHES: u32 = 64;
pub const CLUSTER_RADIUS: i32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Off,
    Peaceful,
    Raid,
    Full,
    NoInsects,
}

impl Refusal {
    pub fn line(self) -> Line {
        match self {
            Refusal::Off => line!("message.foundry_settlements.infest_off", "Infestations are switched off."),
            Refusal::Peaceful => line!("message.foundry_settlements.infest_peaceful", "There are no infestations on peaceful."),
            Refusal::Raid => line!("message.foundry_settlements.infest_raid", "No infestation during a raid."),
            Refusal::Full => line!("message.foundry_settlements.infest_full", "The colony already has the most hives."),
            Refusal::NoInsects => line!("message.foundry_settlements.infest_no_insects", "Every hive insect is switched off."),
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

pub fn mining_triggered(_y: i32, _now: u64, _last_mining: u64, _rules: &Settings, _roll: u32) -> bool {
    false
}

/// Drops hive sites whose block is gone.
pub fn prune_hives(camp: &mut Camp, gone: impl Fn(Pos) -> bool) {
    camp.infest_sites.retain(|s| s.kind != SiteKind::Hive || !gone(s.pos));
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
    let owner = camp.owner as u64 ^ (camp.owner >> 64) as u64;
    let due = can_start(camp, day, peaceful, camp.raids.active.is_some(), rules)
        && Rng::new(owner ^ day.wrapping_mul(0xD6E8_FEB8_6659_FD93)).chance(CHANCE);
    camp.infest.search_left = if due { SEARCH_BATCHES } else { 0 };
}

/// `first` plus up to `count - 1` random eligible candidates within 6 of it, no two touching.
pub fn pick_cluster(first: Pos, mut candidates: Vec<Pos>, count: usize, rng: &mut Rng, eligible: &dyn Fn(Pos) -> bool) -> Vec<Pos> {
    let mut chosen = vec![first];
    while chosen.len() < count && !candidates.is_empty() {
        let p = candidates.swap_remove(rng.next_u64() as usize % candidates.len());
        let near = (0..3).map(|i| (p[i] - first[i]).pow(2)).sum::<i32>() <= CLUSTER_RADIUS * CLUSTER_RADIUS;
        if near && chosen.iter().all(|&q| (0..3).any(|i| p[i].abs_diff(q[i]) > 1)) && eligible(p) {
            chosen.push(p);
        }
    }
    chosen
}

/// Books a placed outbreak and returns its number.
pub fn record_outbreak(camp: &mut Camp, hives: &[Pos], now: u64) -> u32 {
    camp.infest.outbreaks += 1;
    camp.infest.last_outbreak = now;
    camp.infest.search_left = 0;
    let outbreak = camp.infest.outbreaks;
    for &pos in hives {
        let id = super::sites::next_id(camp);
        camp.infest_sites.push(Site { id, kind: SiteKind::Hive, pos, outbreak: Some(outbreak), ..Default::default() });
    }
    camp.chronicle_add(What::Infestation, hives.len().to_string(), now);
    outbreak
}

pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    if camp.infest.checked_day == now / DAY + 1 {
        return;
    }
    prune_hives(camp, |p| hive_gone(w, p));
    let rules = camp.rt.infest_rules;
    daily(camp, now, w.peaceful(), &rules);
}
