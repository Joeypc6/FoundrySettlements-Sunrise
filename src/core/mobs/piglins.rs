use crate::core::camp::Camp;
use crate::core::traders::Offer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PiglinStance {
    Friendly,
    Vanilla,
    Hostile,
}

pub fn player_goodwill(_camps: &[Camp], _player: u128) -> Option<f32> {
    None
}

pub fn stance(_goodwill: Option<f32>) -> PiglinStance {
    PiglinStance::Vanilla
}

pub fn gift_goodwill(_ingots: u32) -> f32 {
    0.0
}

pub fn offers(_uuid: u128, _day: u64, _ally: bool) -> (Vec<Offer>, u32) {
    (Vec::new(), 0)
}
