use super::{MobEventKind, Settings};
use crate::core::camp::Camp;
use crate::core::{Line, World};

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn event_size(_raid_amount: u32) -> u32 {
    0
}

pub fn pick_event(_settings: &Settings, _is_night: bool, _seed: u64) -> Option<MobEventKind> {
    None
}

pub fn status(_camp: &Camp, _now: u64) -> Vec<Line> {
    Vec::new()
}
