//! #684: what the colony lacks, measured from the real state (jobs that wait, people without a bed, sick people
//! without a hospital bed, stores that are full). A need that lasts a day raises the reason signal a building
//! request waits for; a need that is gone lets the request end by itself.

use super::camp::{overlaps, Camp};
use super::colonist_requests::run::raise_signal;
use super::thoughts::DAY;
use super::{blueprint, pathing, placement, traders, ColonistId, Pos, Vec3, Work, World};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Ticks between two measurements (20 seconds).
pub const LOOK_EVERY: u64 = 400;
/// A need must last this long before anyone asks.
pub const LASTS: u64 = DAY;
/// Open jobs of one work that make a workshop too small for its orders.
pub const BACKLOG: usize = 4;
/// Stores that refused a delivery lately, for a full stockpile.
pub const FULL_STORES: usize = 3;
/// The workshops whose backlog is measured: the work and the need's name.
pub const WORKSHOPS: [(Work, &str); 3] = [(Work::Smith, "backlog_smith"), (Work::Craft, "backlog_craft"), (Work::Tailor, "backlog_tailor")];

/// Every need [`measure`] can report.
pub const NEEDS: [&str; 6] = ["backlog_smith", "backlog_craft", "backlog_tailor", "no_beds", "no_hospital", "full_store"];

/// When each lasting need was first seen (saved, so a restart does not reset the day).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Needs {
    #[serde(default)]
    pub since: BTreeMap<String, u64>,
}

impl Needs {
    pub fn is_empty(&self) -> bool {
        self.since.is_empty()
    }
}

fn hired(camp: &Camp, work: Work) -> Option<ColonistId> {
    camp.colonists.iter().find(|c| c.prisoner.is_none() && c.hired == Some(work)).map(|c| c.id)
}

/// Jobs of `work` no one has taken, when the colony has a staffed hut for it.
fn backlog(camp: &Camp, work: Work) -> bool {
    let staffed = super::colonist_requests::measure::staffed(camp, work.building()) > 0;
    staffed && camp.rt.board.iter().filter(|j| j.key.work() == work && !camp.rt.claims.contains_key(&j.key)).count() >= BACKLOG
}

fn adults(camp: &Camp) -> impl Iterator<Item = &super::camp::Colonist> {
    camp.colonists.iter().filter(|c| c.prisoner.is_none() && c.child_until.is_none())
}

/// The needs that hold now, each with the colonist whose trade it is.
pub fn measure(camp: &Camp) -> Vec<(&'static str, Option<ColonistId>)> {
    let mut found = Vec::new();
    for (work, name) in WORKSHOPS {
        if backlog(camp, work) {
            found.push((name, hired(camp, work)));
        }
    }
    let sleepers = adults(camp).count();
    if sleepers > 1 && sleepers > super::colonist_requests::measure::beds(camp) as usize {
        found.push(("no_beds", adults(camp).find(|c| c.bed.is_none()).map(|c| c.id)));
    }
    let patients: Vec<_> = camp.colonists.iter().filter(|c| c.prisoner.is_none() && c.sick).collect();
    if !patients.is_empty() && patients.len() > camp.hospital_beds().len() {
        found.push(("no_hospital", hired(camp, Work::Doctor).or(patients.first().map(|c| c.id))));
    }
    let full: BTreeSet<Pos> = camp.rt.no_room.keys().map(|(p, _)| *p).collect();
    if full.len() >= FULL_STORES {
        found.push(("full_store", hired(camp, Work::Haul)));
    }
    found
}

impl Camp {
    /// Every [`LOOK_EVERY`] ticks: notes how long each need has lasted and raises the signal of those past a day.
    pub(crate) fn plan_needs(&mut self, now: u64) {
        if now < self.rt.needs_next {
            return;
        }
        self.rt.needs_next = now + LOOK_EVERY;
        let found = measure(self);
        self.needs.since.retain(|name, _| found.iter().any(|(n, _)| n == name));
        self.rt.asks.signals.retain(|s| !NEEDS.contains(&s.name.as_str()) || found.iter().any(|(n, _)| *n == s.name));
        for (name, who) in found {
            let since = *self.needs.since.entry(name.to_owned()).or_insert(now);
            if now.saturating_sub(since) >= LASTS {
                raise_signal(self, name, who, "", now);
            }
        }
    }
}

/// How many cells the reach search may visit.
const REACH: usize = 4_000;
/// The nearest to farthest rings, in blocks from the town hall.
const RINGS: std::ops::RangeInclusive<i32> = 6..=40;
const STEP: i32 = 4;

/// The plot a `work` hut would hold at `origin`, with room for every later level.
fn plot_at(hut: &(blueprint::Blueprint, Vec<blueprint::Blueprint>), origin: Pos, rot: u8) -> (Pos, Pos) {
    placement::footprint(&hut.0, origin, rot, &hut.1)
}

fn grow(plot: (Pos, Pos), by: i32) -> (Pos, Pos) {
    ([plot.0[0] - by, plot.0[1], plot.0[2] - by], [plot.1[0] + by, plot.1[1], plot.1[2] + by])
}

/// A place for a new hut of `work`: free ground near the town hall that no plot or restricted zone touches and a
/// colonist can walk to. None when the colony has no such place.
pub fn suggest_spot(camp: &Camp, w: &dyn World, work: Work) -> Option<Pos> {
    let heart = camp.hall.unwrap_or(camp.center);
    let read = |p: Pos| super::escape::base(w, p);
    let from: Vec3 = traders::centre(traders::ground(w, heart[0], heart[2], heart[1]).unwrap_or(heart));
    let reach: BTreeSet<Pos> = pathing::reachable(&read, from, REACH).into_iter().collect();
    if reach.is_empty() {
        return None;
    }
    let taken: Vec<(Pos, Pos)> = camp.orders.iter().filter(|o| !o.ghosts).flat_map(|o| o.held()).collect();
    let radius = camp.radius.clamp(RINGS.start() + STEP, *RINGS.end());
    let hut = (blueprint::hut(work, 1), (2..=blueprint::MAX_TIER).map(|t| blueprint::hut(work, t)).collect::<Vec<_>>());
    let mut best: Option<(i32, Pos)> = None;
    for ring in (*RINGS.start()..=radius).step_by(STEP as usize) {
        for dx in (-ring..=ring).step_by(STEP as usize) {
            for dz in (-ring..=ring).step_by(STEP as usize) {
                if dx.abs().max(dz.abs()) != ring {
                    continue;
                }
                let Some(origin) = traders::ground(w, heart[0] + dx, heart[2] + dz, heart[1]) else {
                    continue;
                };
                let plot = plot_at(&hut, origin, 0);
                let clear = !taken.iter().any(|t| overlaps(grow(plot, 1), *t)) && !camp.restricted(origin);
                if clear && reach.contains(&origin) && best.is_none_or(|(d, _)| ring < d) {
                    best = Some((ring, origin));
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map(|(_, p)| p)
}
