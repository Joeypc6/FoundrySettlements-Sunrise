//! The graveyard hut's section of the hut page: its dead (MineColonies' resting citizens), latest first.

use super::hut;
use super::paper::{Row, Rows, Tone};
use super::registry::SectionDef;
use super::view::Txt;
use crate::core::camp::Workplace;
use crate::core::screens::Click;

pub const RESTING: SectionDef = SectionDef {
    tab: hut::HOME.id,
    order: 100,
    header: Some("ui.foundry_settlements.hut_resting"),
    visible: |x| x.hut().is_some_and(|w| w.building_id() == "graveyard"),
    build: |b, x| {
        if let Some(w) = x.hut() {
            resting(b, w)
        }
    },
};

fn resting(b: &mut Rows, w: &Workplace) {
    let camp = b.camp;
    for corpse in camp.corpses.iter().filter(|c| c.placed && camp.can_revive_corpse(c.id).is_ok()) {
        let marked = camp.revival_marks.contains(&corpse.id);
        let click = Click::RevivalMark { corpse: corpse.id, pos: corpse.pos, mark: !marked };
        b.button(Some(Txt::lit(corpse.name.clone())), Txt::key(if marked { "ui.foundry_settlements.revival_unmark" } else { "ui.foundry_settlements.revival_mark" }), None, click, true, marked);
    }
    let mut any = false;
    for r in camp.burials.iter().rev().filter(|r| r.hut == Some(w.id)).take(60) {
        any = true;
        b.push(Row::pair(Txt::lit(r.name.clone()), Txt::Key { key: "ui.foundry_settlements.grave_day".into(), args: vec![Txt::lit((r.died / crate::core::thoughts::DAY).to_string())] }));
    }
    if !any {
        b.push(Row::text(Txt::key("ui.foundry_settlements.hut_resting_none"), Tone::Muted));
    }
}
