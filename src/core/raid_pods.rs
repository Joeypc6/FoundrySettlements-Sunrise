//! RAID2-3 (#891): skyfall raids. After a short warning the raiders come down inside the settlement, around the
//! town hall or scattered among the buildings. One layer of roof gives way under them; anything thicker, such as
//! a mountain, keeps them out. With no such place left they walk in from outside like any other raid.

use super::body::Rng;
use super::camp::Camp;
use super::claims::Claim;
use super::raid_tactics::Tactic;
use super::raids::{self, Active, Horde, Phase, Spawn};
use super::raiders::{self, RAVAGER, Unit};
use super::{BlockView, Pos, World, hazard, raid_move, raid_run};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// From the warning to the landing: half a minute.
pub const WARNING_TICKS: u64 = 600;
/// Raiders that come down together.
pub const PER_SPOT: u32 = 3;
const MOST_SPOTS: u32 = 8;
/// Tries for each landing spot.
const TRIES: u32 = 12;
const SPREAD: u64 = 10;
/// How far around its spot a group comes down.
const GROUP: i32 = 3;
/// Raiders on one block at most, far below what the game crushes.
const PER_CELL: u32 = 4;
/// How far up a roof is looked for.
const CLEARANCE: i32 = 40;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Landing {
    /// The tick they come down.
    pub at: u64,
    pub spots: Vec<Pos>,
    /// The size was not an operator's, so only [`Tactic::share`] of them come down.
    pub thinned: bool,
}

/// What is over the standing place `p`: `None` when it is too thick to come through, else the one block that
/// gives way, if there is any.
pub fn cover(w: &dyn World, p: Pos) -> Option<Option<Pos>> {
    let mut thin = None;
    for up in 2..=CLEARANCE {
        let q = [p[0], p[1] + up, p[2]];
        match w.block(q) {
            BlockView::Unloaded => return None,
            BlockView::Air => {}
            BlockView::Block { .. } if thin.is_some() => return None,
            BlockView::Block { .. } => thin = Some(q),
        }
    }
    w.open_sky([p[0], p[1] + CLEARANCE + 1, p[2]]).then_some(thin)
}

/// The clearance a unit needs: blocks to each side of its own, and upwards. A ravager is two wide, its rider sits on top.
fn size(unit: &Unit) -> (i32, i32) {
    match (unit.kind == RAVAGER, unit.rider.is_some()) {
        (true, true) => (1, 4),
        (true, false) => (1, 3),
        (false, true) => (0, 4),
        (false, false) => (0, 2),
    }
}

/// Whether a unit of this size stands free and unharmed at `p`, on a floor and off fire, lava, cactus and the like.
pub(super) fn fits(w: &dyn World, p: Pos, (side, tall): (i32, i32)) -> bool {
    let harmless = |q: Pos| !w.block(q).id().is_some_and(hazard);
    matches!(w.block([p[0], p[1] - 1, p[2]]), BlockView::Block { .. })
        && (-side..=side).all(|dx| {
            (-side..=side).all(|dz| harmless([p[0] + dx, p[1] - 1, p[2] + dz]) && (0..tall).all(|up| w.block([p[0] + dx, p[1] + up, p[2] + dz]) == BlockView::Air))
        })
}

/// Whether the way from `a` to `b` is open at head height, so that nobody ends up in a closed room next door.
fn open_between(w: &dyn World, a: Pos, b: Pos) -> bool {
    let n = (b[0] - a[0]).abs().max((b[2] - a[2]).abs()).max(1);
    let along = |from: i32, to: i32, i: i32| from + (f64::from((to - from) * i) / f64::from(n)).round() as i32;
    (0..=n).all(|i| w.block([along(a[0], b[0], i), a[1].max(b[1]) + 1, along(a[2], b[2], i)]) == BlockView::Air)
}

/// Where the group of `spot` comes down: landing ground around it, in the same room, in a random order.
fn cells(camp: &Camp, w: &dyn World, raid: &Active, spot: Pos, rng: &mut Rng) -> Vec<Pos> {
    let around = (-GROUP..=GROUP).flat_map(|dx| (-GROUP..=GROUP).map(move |dz| [spot[0] + dx, spot[1], spot[2] + dz]));
    let mut out: Vec<Pos> = around.filter_map(|p| raids::floor_near(w, p, 0, 1)).filter(|&p| may_land(camp, w, raid, p) && open_between(w, spot, p)).collect();
    for i in (1..out.len()).rev() {
        out.swap(i, (rng.next_u64() % (i as u64 + 1)) as usize);
    }
    out
}

/// A place for the `i`th unit: the emptiest that fits it around its own spot, else around the next ones.
fn place(w: &dyn World, groups: &[Vec<Pos>], used: &mut HashMap<Pos, u32>, i: usize, unit: &Unit) -> Option<Pos> {
    let first = i / PER_SPOT as usize;
    let at = (0..groups.len()).find_map(|k| {
        let free = |p: &&Pos| used.get(*p).copied().unwrap_or(0) < PER_CELL && fits(w, **p, size(unit));
        groups[(first + k) % groups.len()].iter().filter(free).min_by_key(|p| used.get(*p).copied().unwrap_or(0)).copied()
    })?;
    *used.entry(at).or_default() += 1;
    Some(at)
}

/// A place at the edge of the settlement for who found none inside, spread as at the camp fires.
fn at_edge(w: &dyn World, edge: Pos, unit: &Unit, rng: &mut Rng) -> Pos {
    (0..TRIES).map(|_| raid_run::muster(w, edge, &[], rng)).find(|&p| fits(w, p, size(unit))).unwrap_or(edge)
}

/// Whether raiders may come down at `p`: the settlement's own land, under open sky or a roof that gives way.
fn may_land(camp: &Camp, w: &dyn World, raid: &Active, p: Pos) -> bool {
    Claim::of(camp).holds(p)
        && fits(w, p, (0, 2))
        && !w.foreign_claim(p, camp.hall.unwrap_or(camp.center))
        && match cover(w, p) {
            None => false,
            Some(None) => true,
            Some(Some(roof)) => camp.rt.raid_settings.break_blocks && raid_move::breakable(camp, w, raid, roof),
        }
}

/// Up to `n` landing spots, around the town hall or scattered among the buildings.
fn spots(camp: &Camp, w: &dyn World, raid: &Active, n: u32, rng: &mut Rng) -> Vec<Pos> {
    let around: Vec<Pos> = if rng.chance(0.5) { Vec::new() } else { raids::buildings(camp).iter().map(|s| s.at).collect() };
    let mut out: Vec<Pos> = Vec::new();
    for _ in 0..n * TRIES {
        if out.len() >= n as usize {
            break;
        }
        let near = if around.is_empty() { camp.hall.unwrap_or(camp.center) } else { around[(rng.next_u64() % around.len() as u64) as usize] };
        let mut off = || (rng.next_u64() % (2 * SPREAD + 1)) as i32 - SPREAD as i32;
        let p = [near[0] + off(), near[1], near[2] + off()];
        let Some(at) = raids::floor_near(w, p, 0, 6) else { continue };
        if !out.iter().any(|q| super::manhattan(*q, at) < 3) && may_land(camp, w, raid, at) {
            out.push(at);
        }
    }
    out
}

fn wanted(raid: &Active) -> u32 {
    raid.initial.div_ceil(PER_SPOT).clamp(1, MOST_SPOTS)
}

/// Books the landing; false when the settlement has no place for one.
pub(super) fn prepare(camp: &Camp, w: &dyn World, raid: &mut Active, rng: &mut Rng) -> bool {
    raid.initial = raid.points.iter().map(|p| p.horde.total()).sum();
    let spots = spots(camp, w, raid, wanted(raid), rng);
    if spots.is_empty() {
        return false;
    }
    raid.landing = Some(Landing { at: raid.started + WARNING_TICKS, spots, thinned: false });
    true
}

/// The units that come, as many as the server's cap holds, with the raid's size and horde set to them.
fn crew(camp: &Camp, raid: &mut Active, thinned: bool) -> Vec<Unit> {
    if thinned {
        raid.amount = (raid.amount * Tactic::Skyfall.share() / 100).max(1);
        raid.points[0].horde = Horde::of_culture(raid.culture, raid.amount);
    }
    let hordes: Vec<Horde> = raid.points.iter().map(|p| p.horde).collect();
    let mut units: Vec<Unit> = raiders::units(raid.culture, &hordes, raid.tier, raid.amount).into_iter().flatten().collect();
    let mut room = camp.rt.raid_settings.max_raiders.max(0) as u32 + 1;
    units.retain(|u| {
        let fits = heads(u) <= room;
        room -= if fits { heads(u) } else { 0 };
        fits
    });
    units
}

fn heads(unit: &Unit) -> u32 {
    1 + u32::from(unit.rider.is_some())
}

/// The raid's size and its number of raiders once they land, for the reports made at the warning.
pub(super) fn expected(camp: &Camp, raid: &Active) -> (u32, u32) {
    let mut coming = raid.clone();
    let units = crew(camp, &mut coming, raid.landing.as_ref().is_some_and(|l| l.thinned));
    (coming.amount, units.iter().map(heads).sum())
}

/// Smoke over the landing spots until the time has come, then the raiders; `raid.landing` is gone once they are down.
pub(super) fn step(camp: &mut Camp, w: &mut dyn World, raid: &mut Active) {
    let Some(landing) = raid.landing.clone() else { return };
    let now = w.time();
    if now < landing.at {
        for &at in &landing.spots {
            w.skyfall_smoke(at);
        }
        return;
    }
    // Nobody near: they come down once the settlement's ground is there.
    if w.block(camp.hall.unwrap_or(camp.center)) == BlockView::Unloaded {
        return;
    }
    let mut rng = Rng::new(raid.started ^ now.rotate_left(32) ^ 0x534b_5946);
    let mut down: Vec<Pos> = landing.spots.iter().copied().filter(|&p| may_land(camp, w, raid, p)).collect();
    if down.is_empty() {
        down = spots(camp, w, raid, wanted(raid), &mut rng);
    }
    let from_above = !down.is_empty();
    let Some(edge) = raid.points.first().map(|p| p.spawn) else { return };
    if !from_above && w.block(edge) == BlockView::Unloaded {
        return;
    }
    let units = crew(camp, raid, from_above && landing.thinned);
    let groups: Vec<Vec<Pos>> = down.iter().map(|&p| cells(camp, w, raid, p, &mut rng)).collect();
    let mut used = HashMap::new();
    for (i, unit) in units.into_iter().enumerate() {
        let at = place(w, &groups, &mut used, i, &unit).unwrap_or_else(|| at_edge(w, edge, &unit, &mut rng));
        let spawn = Spawn { kind: unit.kind, at: raid_run::centred(at), level: raid.level, diff_mod: raid.diff_mod, tier: raid.tier, elite: unit.elite, rider: unit.rider };
        raid_run::bring(w, &mut raid.points[0].members, &spawn);
    }
    raid.landing = None;
    raid.initial = raid_run::alive(raid);
    if raid.initial == 0 {
        return;
    }
    if from_above {
        for &at in used.keys() {
            if let Some(Some(roof)) = cover(w, at) {
                raid_move::smash(camp, w, raid, roof);
            }
        }
        w.mortar_burst(down[0]);
    }
    if let Some(record) = camp.raids.history.last_mut().filter(|r| r.at == raid.started) {
        record.amount = raid.amount;
    }
    raid.updated = now;
    raid.phase = Phase::Raiding;
    camp.rt.jail.notes.push(if from_above {
        line!("message.foundry_settlements.raid_skyfall_down", "The raiders have landed inside the settlement!")
    } else {
        line!("message.foundry_settlements.raid_skyfall_edge", "Your roofs left the raiders no place to land. They come on foot!")
    });
}
