use crate::core::animals::data::AnimalDef;
use crate::core::camp::Camp;
use crate::core::World;

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn may_hunt(_predator: &AnimalDef, _prey_size: f32) -> bool {
    false
}

pub fn may_steal(_fox_thefts_today: u8, _colony_thefts_tonight: u8) -> bool {
    false
}
