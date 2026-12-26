//! RAID2-3 (#891): skyfall raids. After a short warning the raiders come down inside the settlement, around the
//! town hall or scattered among the buildings. One layer of roof gives way under them; anything thicker, such as
//! a mountain, keeps them out. With no such place left they walk in from outside like any other raid.

use super::body::Rng;
use super::camp::Camp;
use super::claims::Claim;
use super::raids::{self, Active, Phase, Spawn};
use super::{BlockView, Pos, World, raid_move, raid_run, raiders};
use crate::line;
use serde::{Deserialize, Serialize};

/// From the warning to the landing: half a minute.
pub const WARNING_TICKS: u64 = 600;
/// Raiders that come down together.
pub const PER_SPOT: u32 = 3;
const MOST_SPOTS: u32 = 8;
/// Tries for each landing spot.
const TRIES: u32 = 12;
const SPREAD: u64 = 10;
/// How far up a roof is looked for.
const CLEARANCE: i32 = 40;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Landing {
    /// The tick they come down.
    pub at: u64,
    pub spots: Vec<Pos>,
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

/// Whether raiders may come down at `p`: the settlement's own land, under open sky or a roof that gives way.
fn may_land(camp: &Camp, w: &dyn World, raid: &Active, p: Pos) -> bool {
    Claim::of(camp).holds(p)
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
    raid.landing = Some(Landing { at: raid.started + WARNING_TICKS, spots });
    true
}

/// Smoke over the landing spots until the time has come, then the raiders; `raid.landing` is gone once they are down.
pub(super) fn step(camp: &mut Camp, w: &mut dyn World, raid: &mut Active) {
    let Some(landing) = raid.landing.as_ref() else { return };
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
    let mut down: Vec<Pos> = landing.spots.iter().copied().filter(|&p| raids::floor_near(w, p, 0, 0).is_some() && may_land(camp, w, raid, p)).collect();
    if down.is_empty() {
        down = spots(camp, w, raid, wanted(raid), &mut rng);
    }
    let from_above = !down.is_empty();
    if !from_above {
        let Some(edge) = raid.points.first().map(|p| p.spawn).filter(|&p| w.block(p) != BlockView::Unloaded) else { return };
        down.push(edge);
    }
    let hordes: Vec<raids::Horde> = raid.points.iter().map(|p| p.horde).collect();
    let units: Vec<raiders::Unit> = raiders::units(raid.culture, &hordes, raid.tier, raid.amount).into_iter().flatten().collect();
    let mut room = camp.rt.raid_settings.max_raiders.max(0) as usize + 1;
    for (i, unit) in units.into_iter().enumerate() {
        if 1 + usize::from(unit.rider.is_some()) > room {
            continue;
        }
        let at = down[i / PER_SPOT as usize % down.len()];
        let spawn = Spawn { kind: unit.kind, at: raid_run::centred(at), level: raid.level, diff_mod: raid.diff_mod, tier: raid.tier, elite: unit.elite, rider: unit.rider };
        room -= raid_run::bring(w, &mut raid.points[0].members, &spawn);
    }
    if from_above {
        for &at in &down {
            if let Some(Some(roof)) = cover(w, at) {
                raid_move::smash(camp, w, raid, roof);
            }
        }
        w.mortar_burst(down[0]);
    }
    raid.landing = None;
    raid.initial = raid_run::alive(raid);
    raid.updated = now;
    raid.phase = Phase::Raiding;
    camp.rt.jail.notes.push(if from_above {
        line!("message.foundry_settlements.raid_skyfall_down", "The raiders have landed inside the settlement!")
    } else {
        line!("message.foundry_settlements.raid_skyfall_edge", "Your roofs left the raiders no place to land. They come on foot!")
    });
}
