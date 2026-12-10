//! Colonists follow the mod's own paths (`core::pathing`); the brain's walking is the fallback.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::*;

use super::state::steer;
use crate::core::pathing::{Cell, Order, Walker};
use crate::core::{Pos, Vec3};

#[derive(Default)]
struct Follow {
    walker: Walker,
    /// The navigation holds the mod's path (or the mod climbs), so the brain must not walk elsewhere.
    own: bool,
    sprint_managed: bool,
}

static FOLLOWS: Mutex<Option<HashMap<EntityRef, Follow>>> = Mutex::new(None);

/// Never held across a host call: a hook fired by one may ask [`following`].
fn follows<T>(f: impl FnOnce(&mut HashMap<EntityRef, Follow>) -> T) -> T {
    f(FOLLOWS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new))
}

pub fn reset() {
    follows(HashMap::clear);
}

pub fn following(entity: EntityRef) -> bool {
    follows(|m| m.get(&entity).is_some_and(|f| f.own))
}

pub fn progressed(entity: EntityRef) -> Option<u64> {
    follows(|m| m.get(&entity).filter(|f| f.own).and_then(|f| f.walker.progressed()))
}

pub fn end(entity: EntityRef) -> Option<Vec3> {
    follows(|m| m.get(&entity).filter(|f| f.own).and_then(|f| f.walker.end()))
}

pub fn repath(entity: EntityRef) {
    follows(|m| {
        if let Some(f) = m.get_mut(&entity) {
            f.walker.repath();
        }
    });
}

/// One tick of walking `entity` toward `goal`.
pub fn walk(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, goal: Pos, speed: f64, now: u64, sprint: Option<bool>) {
    steer(entity, Some((goal, speed)));
    let Some(at) = entity.position(&*host) else { return };
    let Some(mob) = host.mob(entity) else { return };
    // A body lying down neither jumps nor climbs: the brain's walking crawls it.
    if entity.pose(&*host) != Some("standing") {
        if sprint.is_some() {
            let _ = entity.set_sprinting(host, false);
        }
        stop(host, level, entity);
        steer(entity, Some((goal, speed)));
        return;
    }
    if let Some(sprint) = sprint {
        let _ = entity.set_sprinting(host, sprint);
    }
    let mut follow = follows(|m| m.remove(&entity)).unwrap_or_default();
    follow.sprint_managed |= sprint.is_some();
    let (order, doors) = follow.walker.drive(&|p| cell(&*host, level, p), at, goal, now);
    follow.own = order != Order::Vanilla;
    follows(|m| m.insert(entity, follow));
    for (p, open) in doors {
        set_open(host, level, p, open);
    }
    match order {
        Order::Follow(nodes) => {
            let nodes = nodes.iter().map(|p| PathNode::new([f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])).collect();
            if let Err(e) = mob.move_to_path(host, nodes, speed) {
                log::debug!("foundry: the navigation refused a path: {e:?}");
            }
        }
        Order::Climb(velocity) => {
            mob.stop(host);
            let _ = entity.set_delta_movement(host, velocity);
        }
        Order::Vanilla => {}
    }
}

/// Releases the colonist: its own path ends and the doors it held open shut.
pub fn stop(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef) {
    steer(entity, None);
    let Some(mut follow) = follows(|m| m.remove(&entity)) else { return };
    if follow.sprint_managed {
        let _ = entity.set_sprinting(host, false);
    }
    if follow.own {
        if let Some(mob) = host.mob(entity) {
            mob.stop(host);
        }
    }
    if let Some(at) = entity.position(&*host) {
        for p in follow.walker.release(at) {
            set_open(host, level, p, false);
        }
    }
}

fn cell(host: &dyn Host, level: LevelRef, p: Pos) -> Cell {
    let Some(state) = level.block_state(host, p) else { return Cell::UNKNOWN };
    let states = host.block_states();
    if states.is_air(state) == Some(true) {
        return Cell::AIR;
    }
    let Some(id) = state.block().id(host) else { return Cell::UNKNOWN };
    let open = states.metadata().is_some_and(|m| matches!(state.property(&*m, "open"), Ok(Some("true"))));
    let boxes = match states.collision(state) {
        Some(StateCollision::Fixed(boxes) | StateCollision::Contextual(boxes)) => boxes,
        // A shape that differs by position: the mod's decals lie flat, anything else is a full block.
        _ if states.replaceable(state) == Some(true) || id == crate::core::filth::BLOCK => Vec::new(),
        _ => vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]],
    };
    Cell::of(id, open, &boxes)
}

/// Opens or shuts the door, gate or trapdoor at `p`, both halves of a door.
fn set_open(host: &mut dyn ServerHost, level: LevelRef, p: Pos, open: bool) {
    let want = if open { "true" } else { "false" };
    let half = |host: &dyn Host, p: Pos| {
        let state = level.block_state(host, p)?;
        let meta = host.block_states().metadata()?;
        if state.property(&*meta, "open").ok().flatten()? == want {
            return None;
        }
        Some((state.block(), meta.with(state, "open", want).ok()?))
    };
    let Some((block, state)) = half(&*host, p) else { return };
    let above = [p[0], p[1] + 1, p[2]];
    let upper = half(&*host, above).filter(|(b, _)| *b == block);
    for (p, state) in [(p, Some(state)), (above, upper.map(|u| u.1))] {
        let Some(state) = state else { continue };
        super::world::intend_state(&*host, p, state);
        let _ = level.set_block(host, p, state, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE);
    }
}
