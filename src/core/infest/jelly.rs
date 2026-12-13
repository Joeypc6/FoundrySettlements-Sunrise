//! I6: hive jelly nutrition, rot immunity, recreation, poisoning and cooking (specs/INFESTATION.md 7).

pub fn is_jelly(item: &str) -> bool {
    item == super::HIVE_JELLY
}

pub fn nutrition(item: &str) -> Option<u32> {
    is_jelly(item).then_some(2)
}

pub fn never_rots(item: &str) -> bool {
    is_jelly(item)
}

pub fn deteriorate_rate(item: &str) -> f32 {
    if is_jelly(item) { 6.0 } else { 0.0 }
}

pub fn raw_recreation(item: &str) -> f32 {
    if is_jelly(item) { 8.0 } else { 0.0 }
}

pub fn raw_poison_chance(item: &str) -> f32 {
    if is_jelly(item) { 0.02 } else { 0.0 }
}

// Colonists do not cook multi-ingredient meals yet, so jelly-as-meat is a player crafting recipe only.
pub fn cook_recipe() -> Option<(&'static str, &'static str)> {
    None
}
