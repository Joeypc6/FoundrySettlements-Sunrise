use super::GUANO;
use crate::core::camp::{Camp, ZoneKind, block_of};
use crate::core::claims::Claim;
use crate::core::jobs::{Detail, Job, JobKey};
use crate::core::{BlockView, CROPS, ColonistId, Pos, Reason, World};

pub const DROP_CAP: usize = 8;
pub const DROP_INTERVAL: u64 = 24_000;
const CHECK_EVERY: u64 = 200;
const CAP_RADIUS: i32 = 4;
const FLOOR_DEPTH: i32 = 16;

pub fn is_fertiliser(item: &str) -> bool {
    item == GUANO
}

pub fn may_drop(nearby: usize, enabled: bool) -> bool {
    enabled && nearby < DROP_CAP
}

pub fn due(now: u64, last_drop: u64) -> bool {
    now.saturating_sub(last_drop) >= DROP_INTERVAL
}

/// A bat hangs right under a block.
fn resting(w: &dyn World, cell: Pos) -> bool {
    matches!(w.block([cell[0], cell[1] + 1, cell[2]]), BlockView::Block { .. })
}

fn floor_under(w: &dyn World, cell: Pos) -> Option<Pos> {
    (1..=FLOOR_DEPTH)
        .map(|d| [cell[0], cell[1] - d, cell[2]])
        .find(|p| matches!(w.block(*p), BlockView::Block { .. }))
        .map(|p| [p[0], p[1] + 1, p[2]])
}

pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    if !camp.rt.mob_rules.bat_guano || camp.rt.guano_check_at.is_some_and(|t| now >= t && now < t + CHECK_EVERY) {
        return;
    }
    camp.rt.guano_check_at = Some(now);
    let bats = w.bats_in_claim(&Claim::of(camp));
    camp.roosts.retain(|(uuid, last)| now.saturating_sub(*last) < 2 * DROP_INTERVAL || bats.iter().any(|(b, _)| b == uuid));
    for (uuid, pos) in bats {
        let cell = block_of(pos);
        let Some(entry) = camp.roosts.iter().position(|(u, _)| *u == uuid) else {
            camp.roosts.push((uuid, now));
            continue;
        };
        if !due(now, camp.roosts[entry].1) || !resting(w, cell) {
            continue;
        }
        let Some(floor) = floor_under(w, cell) else { continue };
        let nearby: u32 = w.items(floor, CAP_RADIUS).iter().filter(|l| l.item == GUANO).map(|l| l.count).sum();
        if may_drop(nearby as usize, true) && w.drop_item(floor, GUANO) {
            camp.roosts[entry].1 = now;
        }
    }
}

pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    let farms: Vec<_> = camp.zones.iter().filter(|z| z.kind == ZoneKind::Farm).collect();
    let stocked = || camp.stock(w, GUANO) > 0 || camp.colonists.iter().any(|c| w.cargo(c.id).contains_key(GUANO));
    if !camp.rt.mob_rules.bat_guano || farms.is_empty() || !stocked() {
        return;
    }
    let claim = Claim::of(camp);
    let open = |p: &Pos| claim.holds(*p) && growing(w, *p) && !camp.rt.backoff.contains_key(&JobKey::Plant { pos: *p });
    for zone in farms {
        // A zone marks either the soil or the crops standing on it.
        if let Some(pos) = zone.cells().flat_map(|p| [p, [p[0], p[1] + 1, p[2]]]).find(open) {
            board.push(Job { key: JobKey::Plant { pos }, at: pos, urgent: false, detail: Detail::Plant { seed: GUANO.to_owned() } });
        }
    }
}

/// Uses one guano on the crop at `pos`; it is only taken once the bone meal effect worked.
pub(crate) fn fertilise(camp: &Camp, w: &mut dyn World, id: ColonistId, pos: Pos) -> Result<bool, Reason> {
    if !camp.rt.mob_rules.bat_guano || !Claim::of(camp).holds(pos) || !growing(w, pos) {
        return Ok(true);
    }
    if w.cargo(id).get(GUANO).copied().unwrap_or(0) == 0 {
        return Err(Reason::WaitingFor(GUANO.to_owned()));
    }
    w.apply_bone_meal(id, pos)?;
    w.consume(id, GUANO)?;
    Ok(true)
}

pub(crate) fn growing(w: &dyn World, p: Pos) -> bool {
    matches!(w.block(p), BlockView::Block { id, mature: false } if CROPS.iter().any(|(_, c)| *c == id))
}
