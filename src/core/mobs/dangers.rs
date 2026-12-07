use super::DangerKind;
use crate::core::camp::Camp;
use crate::core::{Pos, World};

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn in_danger(camp: &Camp, p: Pos) -> bool {
    camp.dangers.iter().any(|d| {
        if d.cleared {
            return false;
        }
        let dx = i64::from(p[0] - d.pos[0]);
        let dz = i64::from(p[2] - d.pos[2]);
        let r = i64::from(d.radius);
        dx * dx + dz * dz <= r * r
    })
}

pub fn record_danger(_camp: &mut Camp, _kind: DangerKind, _pos: Pos) -> bool {
    false
}

pub fn clear_danger(_camp: &mut Camp, _id: u32, _now: u64) -> bool {
    false
}
