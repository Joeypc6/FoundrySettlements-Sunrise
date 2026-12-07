use super::camp::Camp;
use super::{ColonistId, Pos};

pub const MAX_RAIDS: u8 = 3;
pub const MAX_DAYS: u32 = 40;

pub fn pick_for_raid(_camp: &Camp, _faction: u8) -> Option<u32> {
    None
}

pub fn on_spotted(_camp: &mut Camp, _record_id: u32, _now: u64) {}

pub fn on_killed(_camp: &mut Camp, _record_id: u32, _now: u64) {}

pub fn on_captured(_camp: &mut Camp, _record_id: u32, _cot: Pos, _now: u64) -> Option<ColonistId> {
    None
}

pub fn on_raid_ended(_camp: &mut Camp, _record_id: u32) {}
