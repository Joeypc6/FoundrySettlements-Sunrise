use crate::core::animals::data::AnimalDef;
use crate::core::camp::Camp;
use crate::core::World;

pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    for c in &mut camp.colonists {
        let Some(pos) = w.colonist_pos(c.id) else { continue };
        let around = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
        let mut cat = false;
        let mut parrot = false;
        for animal in w.creatures(around, 8) {
            if !animal.tamed || animal.corpse || distance_squared(pos, animal.pos) > 64.0 { continue; }
            match w.animal_def(&animal.kind).and_then(|d| d.mood().map(str::to_owned)).as_deref() {
                Some("pet_cat") => cat = true,
                Some("pet_parrot") => parrot = true,
                _ => {}
            }
        }
        if cat { c.thoughts.add(&super::PET_CAT, now, &c.traits); }
        if parrot { c.thoughts.add(&super::PET_PARROT, now, &c.traits); }
    }
}

pub fn distance_squared(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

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
