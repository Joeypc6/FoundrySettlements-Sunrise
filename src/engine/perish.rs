//! TS2 adapter: `/foundry rot`. The ledger, the spoilage and the poisoning run in `core::perish`,
//! `core::deteriorate` and `core::poison` (notices go through the camp's note queue).

use crate::core::camp::Camp;

/// One line per lot of every container, then the totals.
pub fn report(camp: &Camp) -> Vec<String> {
    let mut lines = camp.rot_report();
    lines.push(format!("{} items spoiled or weathered away, {} exposed containers, clock x{}", camp.rt.spoiled, camp.rt.exposed, if camp.rt.rot_scale > 0.0 { camp.rt.rot_scale } else { 1.0 }));
    lines
}
