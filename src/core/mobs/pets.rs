use crate::core::animals::data::AnimalDef;
use crate::core::camp::Camp;
use crate::core::World;

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn pick_breed(_def: &AnimalDef, _seed: u64) -> u8 {
    0
}

pub fn training_steps(_base: u8, _def: &AnimalDef, _breed: u8) -> u8 {
    _base.max(1)
}

pub fn has_phantom_ward(_camp: &Camp, _at: [f64; 3]) -> bool {
    false
}

pub fn parrot_warning_due(_camp: &Camp, _day_time: u64) -> bool {
    false
}
