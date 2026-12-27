//! Pens, roping, slaughter, hunting (spec 5.6, 5.7). H3.

use super::{HerdAnimal, Order, herd, leading};
use crate::core::areas::{self, AllowedArea, Cuboid};
use crate::core::camp::{Camp, Zone, ZoneKind, block_of};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{Counts, Creature, Pos, Reason, Vec3, Work, World, manhattan};

/// Handling XP for roping an animal back to its pen (spec 5.1).
pub const XP_ROPE: u32 = 2;
/// Handling XP for slaughtering an animal (spec 5.1).
pub const XP_SLAUGHTER: u32 = 4;

/// Dwell ticks for leashing, unleashing and slaughtering.
const LEASH_DWELL: u32 = 10;
const UNLEASH_DWELL: u32 = 10;
const SLAUGHTER_DWELL: u32 = 20;

/// Radius used for `restrict_to` around a pasture zone's centre.
pub fn pen_radius(z: &Zone) -> i32 {
    ((z.max[0] - z.min[0]).max(z.max[2] - z.min[2]) / 2).max(2)
}

/// Whether pasture zone `z` accepts animals of `kind` according to `camp.pens` (empty `kinds` = any).
pub fn accepts_kind(camp: &Camp, zone_id: u32, kind: &str) -> bool {
    match camp.pens.get(&zone_id) {
        None => true,
        Some(pen) => pen.kinds.is_empty() || pen.kinds.iter().any(|k| k == kind),
    }
}

pub(crate) fn pasture_zone(camp: &Camp, zone_id: u32) -> Option<&Zone> {
    camp.zones.iter().find(|z| z.id == zone_id && z.kind == ZoneKind::Pasture)
}

/// In pasture `z`: at its blocks, or standing on them, as the zone tool marks the ground.
pub(crate) fn in_pen(z: &Zone, p: Vec3) -> bool {
    in_pen_cell(z, block_of(p))
}

/// [`in_pen`] for a block cell.
pub(crate) fn in_pen_cell(z: &Zone, c: Pos) -> bool {
    z.contains(c) || z.contains([c[0], c[1] - 1, c[2]])
}

/// Whether pen `z` holds cell `c` when looking a pen up: a pen at `c` wins over one under it, so stacked pens never share a body.
pub(crate) fn holds_cell(zones: &[Zone], z: &Zone, c: Pos) -> bool {
    z.contains(c) || (in_pen_cell(z, c) && !zones.iter().any(|o| o.kind == ZoneKind::Pasture && o.contains(c)))
}

/// The pasture holding cell `c`, if any.
pub(crate) fn pen_at(zones: &[Zone], c: Pos) -> Option<&Zone> {
    zones.iter().find(|z| z.kind == ZoneKind::Pasture && holds_cell(zones, z, c))
}

/// Whether an animal of `uuid` feeding at `from` may go to `to`: inside its own pen, else the pen it is in.
pub(crate) fn may_feed(camps: &[Camp], uuid: Option<u128>, from: Pos, to: Pos) -> bool {
    // An allowed area stands in for the pen.
    if let Some(area) = uuid.and_then(|u| camps.iter().find_map(|c| area_of(c, u))) {
        return area.contains(to);
    }
    let own = uuid.and_then(|u| camps.iter().find_map(|c| pen_of(c, u).and_then(|id| pasture_zone(c, id))));
    own.or_else(|| camps.iter().find_map(|c| pen_at(&c.zones, from))).is_none_or(|z| in_pen_cell(z, to))
}

/// The `restrict_to` centre for a body at `p`: the pen's, lifted to the body when it stands on a pen marked on the ground.
pub(crate) fn home_centre(z: &Zone, p: Vec3) -> Pos {
    let mut centre = z.center();
    if !z.contains_point(p) && in_pen(z, p) {
        centre[1] = block_of(p)[1];
    }
    centre
}

fn pick_pen(camp: &Camp, kind: &str, pos: Pos) -> Option<u32> {
    let mut best_inside: Option<(u32, u32)> = None;
    let mut best_on: Option<(u32, u32)> = None;
    let mut best_any: Option<(u32, u32)> = None;
    for z in camp.zones.iter().filter(|z| z.kind == ZoneKind::Pasture) {
        if !accepts_kind(camp, z.id, kind) {
            continue;
        }
        let d = manhattan(pos, z.center());
        if z.contains(pos) {
            if best_inside.is_none_or(|(bd, bid)| (d, z.id) < (bd, bid)) {
                best_inside = Some((d, z.id));
            }
        } else if in_pen_cell(z, pos) && best_on.is_none_or(|(bd, bid)| (d, z.id) < (bd, bid)) {
            best_on = Some((d, z.id));
        }
        if best_any.is_none_or(|(bd, bid)| (d, z.id) < (bd, bid)) {
            best_any = Some((d, z.id));
        }
    }
    best_inside.or(best_on).or(best_any).map(|(_, id)| id)
}

fn find_creature(camp: &Camp, w: &dyn World, handle: u64) -> Option<Creature> {
    if let Some(c) = super::seen(camp, handle) {
        return Some(c.clone());
    }
    let r = camp.radius.min(32);
    w.creatures(camp.center, r).into_iter().find(|c| c.handle == handle)
}

/// Plans `JobKey::Slaughter` for marked animals and `JobKey::Rope` for penned animals outside their pen (spec 5.3, 5.6, 5.7).
pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    if !camp.rt.animal_rules.animals {
        return;
    }
    for row in &camp.herd {
        if row.data.corpse.is_some() {
            continue;
        }
        let handle = super::handle_of(row.uuid);
        let Some(creature) = find_creature(camp, w, handle) else {
            continue;
        };
        if creature.corpse {
            continue;
        }
        if row.marks.slaughter && !camp.animal_on_caravan(row.uuid) && herd::may_slaughter(&row.data, w.animal_def(&creature.kind).as_ref()) {
            // A marked wild animal that hunters can see is theirs (spec 5.7).
            if row.data.owner.is_none() && camp.rt.wild.iter().any(|a| a.handle == handle) {
                continue;
            }
            board.push(Job {
                key: JobKey::Slaughter { target: handle },
                at: block_of(creature.pos),
                urgent: false,
                detail: Detail::Slaughter { kind: creature.kind },
            });
            continue;
        }
        if row.data.owner.is_none() || creature.downed {
            continue;
        }
        let Some(zid) = pen_of(camp, row.uuid) else {
            continue;
        };
        let Some(def) = w.animal_def(&creature.kind) else {
            continue;
        };
        if !def.pen() {
            continue;
        }
        let Some(z) = pasture_zone(camp, zid) else {
            continue;
        };
        if !in_pen(z, creature.pos) {
            board.push(Job {
                key: JobKey::Rope { target: handle, pen: zid },
                at: block_of(creature.pos),
                urgent: false,
                detail: Detail::Rope { kind: creature.kind, to: z.center() },
            });
        }
    }
    for order in &camp.player_slaughter {
        let handle = super::handle_of(order.uuid);
        let Some(creature) = find_creature(camp, w, handle) else { continue };
        let def = w.animal_def(&creature.kind);
        if creature.corpse || !w.animal_data(handle).is_some_and(|data| herd::order_holds(order, &data) && herd::may_slaughter(&data, def.as_ref())) {
            continue;
        }
        board.push(Job {
            key: JobKey::Slaughter { target: handle },
            at: block_of(creature.pos),
            urgent: false,
            detail: Detail::Slaughter { kind: creature.kind },
        });
    }
}

/// Stages `JobKey::Rope` (leash, walk into the pen, unleash) and `JobKey::Slaughter` (walk, slaughter).
#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(
    camp: &mut Camp,
    _i: usize,
    job: &Job,
    w: &dyn World,
    _cargo: &Counts,
    stages: &mut Vec<Stage>,
    _reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    if !camp.rt.animal_rules.animals {
        return Err(Reason::Refused("animals disabled".into()));
    }
    match (&job.key, &job.detail) {
        (JobKey::Rope { target, pen }, Detail::Rope { to, .. }) => {
            stages.push(Stage::timed(job.at, Action::Leash { target: *target }, LEASH_DWELL));
            let spot = pasture_zone(camp, *pen).map_or(*to, |z| leading::pen_spot(w, z));
            stages.push(Stage::timed(spot, Action::Unleash { target: *target, pen: *pen }, UNLEASH_DWELL));
            Ok(())
        }
        (JobKey::Slaughter { target }, Detail::Slaughter { .. }) => {
            stages.push(Stage::timed(job.at, Action::SlaughterAnimal { target: *target }, SLAUGHTER_DWELL));
            Ok(())
        }
        _ => Err(Reason::Refused("unknown job".into())),
    }
}

/// Executes `Action::Leash`, `Action::Unleash` and `Action::SlaughterAnimal`.
pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    let c = camp.colonists[i].id;
    match action {
        Action::Leash { target } => {
            w.leash_animal(c, *target, true)?;
            leading::start(camp, i, *target, now);
            Ok(true)
        }
        Action::Unleash { target, pen } => {
            if !leading::let_go(camp, i, w, *target, *pen, now)? {
                return Ok(false);
            }
            if let Some(z) = pasture_zone(camp, *pen) {
                let centre = leading::position(camp, w, *target).map_or_else(|| z.center(), |p| home_centre(z, p));
                w.restrict_animal(*target, Some((centre, pen_radius(z))));
            }
            camp.gain(i, Work::Ranch, XP_ROPE, now);
            Ok(true)
        }
        Action::SlaughterAnimal { target } => {
            let kind = find_creature(camp, w, *target)
                .map(|c| c.kind)
                .or_else(|| camp.herd.iter().find(|r| super::handle_of(r.uuid) == *target).map(|r| r.kind.clone()));
            let def = kind.and_then(|kind| w.animal_def(&kind));
            if !herd::may_slaughter(&w.animal_data(*target).unwrap_or_default(), def.as_ref()) {
                return Err(Reason::Refused("never slaughtered".into()));
            }
            let marked = camp.herd.iter().any(|r| super::handle_of(r.uuid) == *target && r.marks.slaughter && !camp.animal_on_caravan(r.uuid) && herd::may_slaughter(&r.data, def.as_ref()));
            let ordered = camp
                .player_slaughter
                .iter()
                .any(|o| super::handle_of(o.uuid) == *target && w.animal_data(*target).is_some_and(|data| herd::order_holds(o, &data)));
            if !marked && !ordered {
                return Err(Reason::Refused("no slaughter order".into()));
            }
            w.slaughter_animal(c, *target)?;
            camp.gain(i, Work::Ranch, XP_SLAUGHTER, now);
            if let Some(row) = camp.herd.iter_mut().find(|r| super::handle_of(r.uuid) == *target) {
                row.marks.slaughter = false;
            }
            camp.player_slaughter.retain(|o| super::handle_of(o.uuid) != *target);
            Ok(true)
        }
        _ => Ok(true),
    }
}

/// The camp tick's pen pass: assigns `pen` kinds to matching pastures, applies `restrict_to`,
/// and marks oldest excess adults for auto-slaughter (never babies, bonded or already-marked) (spec 5.6).
pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, _now: u64) {
    if !camp.rt.animal_rules.animals {
        return;
    }

    // Orders lapse with the animal's death, a change of owner or on a kind that is never slaughtered; an unloaded animal keeps its order.
    let mut orders = std::mem::take(&mut camp.player_slaughter);
    orders.retain(|order| {
        let handle = super::handle_of(order.uuid);
        if camp.rt.dead_animals.iter().any(|c| c.handle == handle) {
            return false;
        }
        let Some(data) = w.animal_data(handle) else { return true };
        let def = find_creature(camp, w, handle).and_then(|c| w.animal_def(&c.kind));
        herd::order_holds(order, &data) && herd::may_slaughter(&data, def.as_ref())
    });
    camp.player_slaughter = orders;

    // 1. Assign pens for `pen` kinds and keep in-pen / area-assigned animals restricted.
    let mut restrictions: Vec<(u64, Pos, i32)> = Vec::new();
    let herd_len = camp.herd.len();
    for idx in 0..herd_len {
        let (uuid, kind, pos, owner, order, corpse, current_pen) = {
            let row = &camp.herd[idx];
            (row.uuid, row.kind.clone(), row.pos, row.data.owner, row.data.order, row.data.corpse.is_some(), row.pen)
        };
        if owner.is_none() || corpse {
            continue;
        }
        let is_pen_kind = w.animal_def(&kind).is_some_and(|d| d.pen());
        let assigned = if camp.herd[idx].area.is_some_and(|id| camp.areas.usable(id).is_some()) {
            camp.herd[idx].pen = None;
            None
        } else if is_pen_kind {
            let valid = current_pen.filter(|&zid| pasture_zone(camp, zid).is_some() && accepts_kind(camp, zid, &kind));
            let next = valid.or_else(|| pick_pen(camp, &kind, pos));
            camp.herd[idx].pen = next;
            next
        } else {
            current_pen.filter(|&zid| pasture_zone(camp, zid).is_some())
        };

        if let Some(zid) = assigned {
            let handle = super::handle_of(uuid);
            if let (Some(z), Some(creature)) = (pasture_zone(camp, zid), super::seen(camp, handle)) {
                if !creature.downed && !creature.corpse && (is_pen_kind || order == Order::Free) && in_pen(z, creature.pos) {
                    restrictions.push((handle, home_centre(z, creature.pos), pen_radius(z)));
                }
            }
        }
    }
    for (handle, center, radius) in restrictions {
        w.restrict_animal(handle, Some((center, radius)));
    }
    keep_in_areas(camp, w);

    // 2. A saved mark on an animal that is never slaughtered is taken back.
    for row in camp.herd.iter_mut().filter(|r| r.marks.slaughter) {
        row.marks.slaughter = herd::may_slaughter(&row.data, w.animal_def(&row.kind).as_ref());
    }

    // 3. Auto-slaughter pass per pen with `max_adults > 0` (spec 5.6).
    let caps: Vec<(u32, usize)> = camp
        .pens
        .iter()
        .filter(|&(zid, p)| p.max_adults > 0 && pasture_zone(camp, *zid).is_some())
        .map(|(&zid, p)| (zid, usize::from(p.max_adults)))
        .collect();

    for (zid, max_adults) in caps {
        let mut total_adults = 0usize;
        let mut already_marked = 0usize;
        let mut eligible: Vec<usize> = Vec::new();
        for (idx, row) in adults(camp, zid) {
            total_adults += 1;
            if row.marks.slaughter {
                already_marked += 1;
            } else if row.data.bonded.is_none() && !camp.animal_on_caravan(row.uuid) && herd::may_slaughter(&row.data, w.animal_def(&row.kind).as_ref()) {
                eligible.push(idx);
            }
        }
        let excess = total_adults.saturating_sub(max_adults).saturating_sub(already_marked);
        for idx in eligible.into_iter().take(excess) {
            camp.herd[idx].marks.slaughter = true;
        }
    }
}

/// The allowed area herd animal `uuid` keeps to; none while it travels, follows an order, or starves with nothing to eat inside.
pub(crate) fn area_of(camp: &Camp, uuid: u128) -> Option<&AllowedArea> {
    let row = herd::row(camp, uuid)?;
    let area = camp.areas.usable(row.area?)?;
    let free = row.data.corpse.is_some() || row.data.order != Order::Free || camp.animal_on_caravan(uuid) || camp.rt.area_starved.contains(&uuid);
    (!free).then_some(area)
}

/// The box of `area` an animal at `p` is in, by its own cell or the one it stands on.
fn area_box(area: &AllowedArea, p: Pos) -> Option<Cuboid> {
    let boxes = area.cells.0.boxes();
    boxes.iter().find(|b| b.contains(p)).or_else(|| boxes.iter().find(|b| b.contains([p[0], p[1] - 1, p[2]]))).copied()
}

/// Where to walk an animal at `from` back into `area`: a mob stops one block short, so that block has to be inside too.
/// In a one-block-wide area approached from the side no cell satisfies that check, so the fallback can still stop one block short.
fn way_in(area: &AllowedArea, w: &dyn World, from: Pos) -> Option<Pos> {
    let short_of = |p: Pos| {
        [0, 2].into_iter().filter(move |&k| p[k] != from[k]).map(move |k| {
            let mut stop = p;
            stop[k] += (from[k] - p[k]).signum();
            stop
        })
    };
    let cells = &area.cells.0;
    areas::nearest_stand(cells, w, from, |p| short_of(p).all(|stop| area_box(area, stop).is_some())).or_else(|| areas::nearest_stand(cells, w, from, |_| true))
}

/// Holds the free tamed animals in their allowed areas, and walks back the ones outside.
fn keep_in_areas(camp: &mut Camp, w: &mut dyn World) {
    let placed: Vec<(u128, Creature)> = camp
        .herd
        .iter()
        .filter(|r| r.area.is_some() && r.data.owner.is_some() && r.data.order == Order::Free)
        .filter_map(|r| Some((r.uuid, super::seen(camp, super::handle_of(r.uuid))?.clone())))
        .collect();
    camp.rt.area_starved.clear();
    for (uuid, animal) in placed {
        let def = w.animal_def(&animal.kind);
        let starving = def.as_ref().zip(w.animal_data(animal.handle)).is_some_and(|(def, data)| super::hunger::hunger_stage(&data, def, animal.baby) == super::hunger::Hunger::Starving);
        if starving && def.is_some_and(|def| !super::hunger::has_reachable_food(camp, w, &animal, &def)) {
            camp.rt.area_starved.insert(uuid);
        }
        if animal.downed || animal.corpse || w.animal_busy(animal.handle) {
            continue;
        }
        let here = block_of(animal.pos);
        let Some(area) = area_of(camp, uuid) else { continue };
        if let Some(b) = area_box(area, here) {
            let (min, max) = (b.min(), b.max());
            let reach = ((max[0] - min[0]).min(max[2] - min[2]) / 2).max(1);
            let within = |k: usize| if min[k] + reach <= max[k] - reach { here[k].clamp(min[k] + reach, max[k] - reach) } else { (min[k] + max[k]) / 2 };
            w.restrict_animal(animal.handle, Some(([within(0), here[1], within(2)], reach)));
            camp.rt.area_held.insert(uuid);
        } else if let Some(spot) = way_in(area, w, here) {
            w.restrict_animal(animal.handle, None);
            w.walk_animal(animal.handle, spot);
        }
    }
    let held: Vec<u128> = camp.rt.area_held.iter().copied().filter(|&uuid| area_of(camp, uuid).is_none()).collect();
    for uuid in held {
        let handle = super::handle_of(uuid);
        let penned = herd::row(camp, uuid).is_some_and(|r| r.pen.is_some());
        if !penned && super::seen(camp, handle).is_some() {
            w.restrict_animal(handle, None);
        }
        if penned || super::seen(camp, handle).is_some() || herd::row(camp, uuid).is_none() {
            camp.rt.area_held.remove(&uuid);
        }
    }
}

/// The grown animals of a pen (what its `max_adults` counts), with their herd index.
pub(crate) fn adults(camp: &Camp, zone_id: u32) -> impl Iterator<Item = (usize, &HerdAnimal)> {
    camp.herd.iter().enumerate().filter(move |(_, row)| {
        row.pen == Some(zone_id)
            && row.data.owner.is_some()
            && row.data.corpse.is_none()
            && !super::seen(camp, super::handle_of(row.uuid)).is_some_and(|c| c.baby)
    })
}

/// Columns of pasture `z` with something to graze: foliage in it, or a grass block in or just under it.
pub(crate) fn grass_columns(z: &Zone, foliage: impl Fn(Pos) -> bool, ground: impl Fn(Pos) -> bool) -> u32 {
    let mut count = 0;
    for x in z.min[0]..=z.max[0] {
        for depth in z.min[2]..=z.max[2] {
            if (z.min[1] - 1..=z.max[1]).any(|y| ground([x, y, depth]) || (y >= z.min[1] && foliage([x, y, depth]))) {
                count += 1;
            }
        }
    }
    count
}

/// The pasture zone an animal belongs in (read by N1 and U1).
pub fn pen_of(camp: &Camp, uuid: u128) -> Option<u32> {
    let row = herd::row(camp, uuid)?;
    let zid = row.pen?;
    pasture_zone(camp, zid).map(|z| z.id)
}
