use super::DangerKind;
use crate::core::camp::Camp;
use crate::core::{Pos, World};

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn in_danger(camp: &Camp, p: Pos) -> bool {
    if !camp.rt.rules.old_dangers { return false; }
    camp.dangers.iter().any(|d| {
        if d.cleared {
            return false;
        }
        let dx = i128::from(p[0]) - i128::from(d.pos[0]);
        let dz = i128::from(p[2]) - i128::from(d.pos[2]);
        let r = i128::from(d.radius);
        dx * dx + dz * dz <= r * r
    })
}
pub fn record_danger(camp: &mut Camp, kind: DangerKind, pos: Pos) -> bool {
    if camp.dangers.iter().any(|d| d.kind == kind && d.pos == pos) {
        return false;
    }
    let Some(id) = camp.dangers.iter().map(|d| d.id).max().unwrap_or(0).checked_add(1) else { return false };
    camp.dangers.push(super::Danger { id, kind, pos, ..Default::default() });
    true
}

pub fn clear_danger(camp: &mut Camp, id: u32, now: u64) -> bool {
    let Some(danger) = camp.dangers.iter_mut().find(|d| d.id == id && !d.cleared) else { return false };
    danger.cleared = true;
    for colonist in &mut camp.colonists {
        colonist.thoughts.add(&super::OLD_DANGER_CLEARED, now, &colonist.traits);
    }
    true
}
