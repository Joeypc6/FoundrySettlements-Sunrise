use crate::core::event_structures::{forbidden_block, is_resource_id};
use mod_api::*;
use std::ops::ControlFlow;
use std::sync::Mutex;

const MAX_QUEUED: usize = 32;

static FUNCTIONS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static PLACEMENTS: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
static PLACED: Mutex<Vec<([i32; 3], bool)>> = Mutex::new(Vec::new());

/// Queues a template for `run_queued_placements`: Sunrise refuses a placement from a level tick listener.
pub fn queue_place(id: &str, at: [i32; 3]) -> bool {
    let mut q = PLACEMENTS.lock().unwrap_or_else(|e| e.into_inner());
    if !is_resource_id(id) || q.len() >= MAX_QUEUED {
        return false;
    }
    q.push((id.to_owned(), at));
    true
}

/// Places the queued templates; call from the server tick, outside every level tick.
pub fn run_queued_placements(host: &mut dyn ServerHost, level: LevelRef) {
    let queued = std::mem::take(&mut *PLACEMENTS.lock().unwrap_or_else(|e| e.into_inner()));
    for (id, at) in queued {
        let placed = place(host, level, &id, at);
        PLACED.lock().unwrap_or_else(|e| e.into_inner()).push((at, placed));
    }
}

/// The outcome of the queued placement at `at`, handed out once.
pub fn take_result(at: [i32; 3]) -> Option<bool> {
    let mut done = PLACED.lock().unwrap_or_else(|e| e.into_inner());
    let i = done.iter().position(|&(p, _)| p == at)?;
    Some(done.remove(i).1)
}

/// Drops the closing world's placements.
pub fn reset() {
    PLACEMENTS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    PLACED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Queues one datapack function id; the colony state is held while an event runs, so it runs on the next level tick.
pub fn queue_function(id: &str) -> bool {
    if !is_resource_id(id) {
        return false;
    }
    let mut q = FUNCTIONS.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() >= MAX_QUEUED {
        return false;
    }
    q.push(id.to_owned());
    true
}

/// Runs the queued functions; call only while the colony state is free.
pub fn run_queued_functions(host: &mut dyn ServerHost) {
    let queued = std::mem::take(&mut *FUNCTIONS.lock().unwrap_or_else(|e| e.into_inner()));
    for id in queued {
        if !host.commands().run_command(&format!("function {id}")) {
            log::warn!("Foundry Settlements: event function '{id}' did not run");
        }
    }
}

/// The template's size at `at`, or None when it cannot be read or holds a command, jigsaw or structure block.
pub fn template_size(host: &mut dyn ServerHost, level: LevelRef, id: &str, at: [i32; 3]) -> Option<[i32; 3]> {
    if !is_resource_id(id) {
        return None;
    }
    let mut states = Vec::new();
    let size = level
        .visit_structure_template(host, id, at, StructureRotation::None, StructureMirror::None, &mut |block| {
            if !states.contains(&block.state) {
                states.push(block.state);
            }
            ControlFlow::Continue(())
        })
        .map_err(|e| log::warn!("Foundry Settlements: event template '{id}' cannot be read at {at:?}: {e:?}"))
        .ok()?;
    states
        .into_iter()
        .all(|state| host.block_state_string(state).is_some_and(|name| !forbidden_block(&name)))
        .then_some(size)
}

/// Whether every cell of the volume is loaded, inside the world border and air.
pub fn volume_empty(host: &dyn ServerHost, level: LevelRef, at: [i32; 3], size: [i32; 3]) -> bool {
    let Some(border) = level.world_border(host) else { return false };
    for x in at[0]..at[0].saturating_add(size[0]) {
        for z in at[2]..at[2].saturating_add(size[2]) {
            if f64::from(x) < border[0] || f64::from(z) < border[1] || f64::from(x) + 1.0 > border[2] || f64::from(z) + 1.0 > border[3] {
                return false;
            }
            for y in at[1]..at[1].saturating_add(size[1]) {
                let p = [x, y, z];
                let air = level.in_world_bounds(host, p) == Some(true)
                    && level.is_loaded(host, p)
                    && level
                        .block_state(host, p)
                        .is_some_and(|state| host.block_states().is_air(state) == Some(true));
                if !air {
                    return false;
                }
            }
        }
    }
    true
}

fn place(host: &mut dyn ServerHost, level: LevelRef, id: &str, at: [i32; 3]) -> bool {
    is_resource_id(id)
        && level
            .place_template(
                host,
                &StructureTemplateSource::id(id),
                at,
                at,
                StructureRotation::None,
                StructureMirror::None,
            )
            .map_err(|e| log::warn!("Foundry Settlements: event template '{id}' was not placed at {at:?}: {e:?}"))
            .is_ok()
}
