//! I4: spawner filtering, infested-stone nest flood-fill and miner avoidance (specs/INFESTATION.md 5).

use super::Settings;
use crate::core::Pos;
use crate::core::camp::Camp;

pub fn is_insect_spawner(_entity_id: &str) -> bool {
    false
}

pub fn register_spawner(_camp: &mut Camp, _pos: Pos, _entity_id: &str, _rules: &Settings) -> Option<u32> {
    None
}

pub fn flood_nest(_start: Pos, _is_infested: &dyn Fn(Pos) -> bool) -> Vec<Pos> {
    Vec::new()
}

pub fn register_nest(_camp: &mut Camp, _cells: Vec<Pos>, _rules: &Settings) -> Option<u32> {
    None
}

pub fn miner_skip(_camp: &Camp, _pos: Pos, _block: &str) -> bool {
    false
}
