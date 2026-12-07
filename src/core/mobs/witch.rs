use crate::core::traders::Offer;

pub fn offers(_uuid: u128, _day: u64) -> (Vec<Offer>, u32) {
    (Vec::new(), 0)
}

pub fn is_provoked(_until: u64, _now: u64) -> bool {
    false
}
