use super::{GolemKind, GolemOrder};
use crate::core::camp::{Camp, Colonist, block_of};
use crate::core::claims::Claim;
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{Counts, Line, Pos, Reason, World};
use crate::line;

pub const RESEARCH: &str = "foundry/golemcraft";
pub const IRON_GOLEM: &str = "minecraft:iron_golem";
pub const SNOW_GOLEM: &str = "minecraft:snow_golem";
pub const IRON_BLOCK: &str = "minecraft:iron_block";
pub const SNOW_BLOCK: &str = "minecraft:snow_block";
/// The Golems page's icons: item models, not items.
pub const IRON_ICON: &str = "foundry_settlements:page_iron_golem";
pub const SNOW_ICON: &str = "foundry_settlements:page_snow_golem";
pub const CARVED_PUMPKIN: &str = "minecraft:carved_pumpkin";
pub const JACK_O_LANTERN: &str = "minecraft:jack_o_lantern";
pub const IRON_INGOT: &str = "minecraft:iron_ingot";
pub const REPAIR_THRESHOLD: f32 = 0.75;
pub const REPAIR_AMOUNT: f32 = 25.0;
pub const PUMPKIN_RANGE: i32 = 3;
/// Ticks a placed pumpkin head waits for its golem: the game may tell the join a tick after the placement.
pub const PUMPKIN_TICKS: u64 = 2;
pub const SNOWBALL_DAMAGE: f32 = 1.0;
pub const SLOW_TICKS: i32 = 40;
pub const POST_SLACK: f64 = 1.0;
pub const POST_TAG: &str = "foundry.post:";

pub fn materials(kind: GolemKind) -> &'static [(&'static str, u32)] {
    match kind {
        GolemKind::Iron => &[(IRON_BLOCK, 4), (CARVED_PUMPKIN, 1)],
        GolemKind::Snow => &[(SNOW_BLOCK, 2), (CARVED_PUMPKIN, 1)],
    }
}

pub fn kind_id(kind: GolemKind) -> &'static str {
    match kind {
        GolemKind::Iron => IRON_GOLEM,
        GolemKind::Snow => SNOW_GOLEM,
    }
}

pub fn is_golem(kind: &str) -> bool {
    matches!(kind, IRON_GOLEM | SNOW_GOLEM)
}

pub fn is_pumpkin_head(block_id: &str) -> bool {
    matches!(block_id, CARVED_PUMPKIN | JACK_O_LANTERN)
}

pub fn pumpkin_matches(pumpkin_pos: Pos, pumpkin_tick: u64, golem_pos: [f64; 3], now: u64) -> bool {
    if now.checked_sub(pumpkin_tick).is_none_or(|age| age > PUMPKIN_TICKS) || !golem_pos.iter().all(|v| v.is_finite()) {
        return false;
    }
    let dx = golem_pos[0] - (f64::from(pumpkin_pos[0]) + 0.5);
    let dy = golem_pos[1] - f64::from(pumpkin_pos[1]);
    let dz = golem_pos[2] - (f64::from(pumpkin_pos[2]) + 0.5);
    dx * dx + dy * dy + dz * dz <= f64::from(PUMPKIN_RANGE * PUMPKIN_RANGE)
}

pub fn cap(camp: &Camp) -> usize {
    camp.rt.mob_rules.golem_cap.max(0) as usize
}

pub fn pending_count(camp: &Camp) -> usize {
    camp.golem_orders.iter().filter(|o| !o.done).count()
}

pub fn order(camp: &mut Camp, kind: GolemKind, pos: Pos, living_golems: usize) -> Option<u32> {
    if !can_order(camp, kind, living_golems) || !Claim::of(camp).holds(pos) {
        return None;
    }
    let id = camp.golem_orders.iter().map(|o| o.id).max().unwrap_or(0).saturating_add(1);
    camp.golem_orders.push(GolemOrder { id, kind, pos, done: false });
    Some(id)
}

pub fn cancel(camp: &mut Camp, id: u32) -> bool {
    let before = camp.golem_orders.len();
    camp.golem_orders.retain(|o| o.id != id || o.done);
    camp.golem_orders.len() < before
}

pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    let claim = Claim::of(camp);
    let golems = w.colony_golems(camp.colony_id, &claim);
    if camp.research.has(RESEARCH) && golems.len() < cap(camp) {
        for order in camp.golem_orders.iter().filter(|o| !o.done && claim.holds(o.pos)) {
            board.push(Job {
                key: JobKey::BuildGolem { order: order.id },
                at: order.pos,
                urgent: false,
                detail: Detail::BuildGolem { kind: order.kind, pos: order.pos },
            });
        }
    }
    for (handle, kind, pos, health, max_health) in &golems {
        if kind != IRON_GOLEM || !needs_repair(*health, *max_health) || !pos.iter().all(|v| v.is_finite()) {
            continue;
        }
        let at = block_of(*pos);
        if !claim.holds(at) {
            continue;
        }
        board.push(Job {
            key: JobKey::RepairGolem { golem: *handle },
            at,
            urgent: false,
            detail: Detail::RepairGolem { kind: kind.clone() },
        });
    }
}

pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, _now: u64) {
    let chasing = camp.colonists.iter().any(|c| {
        c.task
            .as_ref()
            .and_then(|t| t.stages.front())
            .is_some_and(|s| matches!(s.action, Action::RepairGolem { .. }))
    });
    if !chasing {
        return;
    }
    let claim = Claim::of(camp);
    let golems = w.colony_golems(camp.colony_id, &claim);
    for c in &mut camp.colonists {
        if let Some(stage) = c.task.as_mut().and_then(|t| t.stages.front_mut()) {
            if let Action::RepairGolem { target } = stage.action {
                if let Some((_, _, pos, _, _)) = golems.iter().find(|(h, _, _, _, _)| *h == target) {
                    if pos.iter().all(|v| v.is_finite()) {
                        stage.at = block_of(*pos);
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(
    camp: &mut Camp,
    _i: usize,
    job: &Job,
    w: &dyn World,
    cargo: &Counts,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    match (&job.key, &job.detail) {
        (JobKey::BuildGolem { order }, Detail::BuildGolem { kind, pos }) => {
            if !camp.research.has(RESEARCH) {
                return Err(Reason::Refused("golemcraft not researched".into()));
            }
            if !camp.golem_orders.iter().any(|o| o.id == *order && !o.done) {
                return Err(Reason::Refused("golem order gone".into()));
            }
            if !Claim::of(camp).holds(*pos) {
                return Err(Reason::Refused("golem spot outside claim".into()));
            }
            for &(item, count) in materials(*kind) {
                camp.fetch(w, item, count, *pos, cargo, stages, reserved)?;
            }
            stages.push(Stage::new(*pos, Action::BuildGolem { order: *order, kind: *kind, pos: *pos }));
            Ok(())
        }
        (JobKey::RepairGolem { golem }, Detail::RepairGolem { .. }) => {
            camp.fetch(w, IRON_INGOT, 1, job.at, cargo, stages, reserved)?;
            stages.push(Stage::new(job.at, Action::RepairGolem { target: *golem }));
            Ok(())
        }
        _ => Err(Reason::Refused("not a golem job".into())),
    }
}

pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, _now: u64) -> Result<bool, Reason> {
    let cid = camp.colonists[i].id;
    match action {
        Action::BuildGolem { order, kind, pos } => {
            if !camp.golem_orders.iter().any(|o| o.id == *order && !o.done) {
                return Ok(true);
            }
            if !camp.research.has(RESEARCH) {
                return Err(Reason::Refused("golemcraft not researched".into()));
            }
            let claim = Claim::of(camp);
            if !claim.holds(*pos) {
                return Err(Reason::Refused("golem spot outside claim".into()));
            }
            if w.colony_golems(camp.colony_id, &claim).len() >= cap(camp) {
                return Err(Reason::Refused("golem cap reached".into()));
            }
            w.build_golem(cid, camp.colony_id, &claim, *kind, *pos)?;
            if let Some(o) = camp.golem_orders.iter_mut().find(|o| o.id == *order) {
                o.done = true;
            }
            Ok(true)
        }
        Action::RepairGolem { target } => {
            w.repair_golem(cid, *target, REPAIR_AMOUNT)?;
            Ok(true)
        }
        _ => Ok(true),
    }
}

pub(crate) fn permitted(camp: &Camp, _c: &Colonist, job: &Job) -> bool {
    match &job.key {
        JobKey::BuildGolem { .. } => camp.research.has(RESEARCH),
        JobKey::RepairGolem { .. } => true,
        _ => true,
    }
}

pub(crate) fn describe(job: &Job) -> Line {
    match &job.detail {
        Detail::RepairGolem { .. } => line!("job.foundry_settlements.repair_golem", "Repair an iron golem"),
        Detail::BuildGolem { kind: GolemKind::Snow, .. } => line!("job.foundry_settlements.build_snow_golem", "Build a snow golem"),
        _ => line!("job.foundry_settlements.build_iron_golem", "Build an iron golem"),
    }
}

pub fn can_order(camp: &Camp, _kind: GolemKind, living_golems: usize) -> bool {
    camp.research.has(RESEARCH) && living_golems.saturating_add(pending_count(camp)) < cap(camp)
}

pub fn needs_repair(health: f32, max_health: f32) -> bool {
    health.is_finite() && max_health.is_finite() && health > 0.0 && max_health > 0.0 && health < max_health * REPAIR_THRESHOLD
}

pub fn post_tag(pos: Pos) -> String {
    format!("{POST_TAG}{},{},{}", pos[0], pos[1], pos[2])
}

pub fn parse_post_tag(tag: &str) -> Option<Pos> {
    let mut parts = tag.strip_prefix(POST_TAG)?.split(',').map(|v| v.parse::<i32>().ok());
    let pos = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(pos)
}

pub fn off_post(post: Pos, at: [f64; 3]) -> bool {
    let dx = at[0] - (f64::from(post[0]) + 0.5);
    let dz = at[2] - (f64::from(post[2]) + 0.5);
    dx * dx + dz * dz > POST_SLACK * POST_SLACK
}

// Vanilla melts a snow golem with `on_fire` damage, the same type as burning.
pub fn melt_blocked(damage_type: &str, burning: bool, melts: bool) -> bool {
    !melts && !burning && crate::core::short(damage_type) == "on_fire"
}

pub fn is_snowball_damage(damage_type: &str) -> bool {
    crate::core::short(damage_type) == "thrown"
}
