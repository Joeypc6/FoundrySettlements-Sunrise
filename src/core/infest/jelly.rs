//! I6: hive jelly nutrition, rot immunity, recreation, poisoning and cooking (specs/INFESTATION.md 7).

pub fn is_jelly(item: &str) -> bool {
    item == super::HIVE_JELLY
}

pub fn nutrition(_item: &str) -> Option<u32> {
    None
}

pub fn never_rots(_item: &str) -> bool {
    false
}

pub fn deteriorate_rate(_item: &str) -> f32 {
    0.0
}

pub fn raw_recreation(_item: &str) -> f32 {
    0.0
}

pub fn raw_poison_chance(_item: &str) -> f32 {
    0.0
}

pub fn cook_recipe() -> Option<(&'static str, &'static str)> {
    None
}
