use crate::core::camp::Camp;
use crate::core::corpses::Corpse;
use crate::core::World;

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn candidates(_camp: &Camp, _now: u64, _peaceful: bool) -> Vec<u32> {
    Vec::new()
}

pub fn risen_kind(_in_water: bool, _hot_dry: bool) -> &'static str {
    "minecraft:zombie"
}

pub fn can_rise(_corpse: &Corpse, _now: u64, _temp_c: f32, _after_hours: i32) -> bool {
    false
}
