//! The graveyard hut's section of the hut page: its dead (MineColonies' resting citizens), latest first.

use super::hut;
use super::paper::{Row, Rows, Tone};
use super::registry::SectionDef;
use super::view::Txt;
use crate::core::camp::Workplace;
use crate::core::screens::Click;
use crate::core::screens::Screen;
use super::sheet::{Sheet, NO_TAB};
use super::view::Body;
use crate::line;

fn revival_button(b: &mut Rows, corpse: &crate::core::corpses::Corpse) {
    if !corpse.placed || b.camp.can_revive_corpse(corpse.id).is_err() { return; }
    let marked = b.camp.revival_marks.contains(&corpse.id);
    let click = Click::RevivalMark { corpse: corpse.id, pos: corpse.pos, mark: !marked };
    b.button(Some(Txt::lit(corpse.name.clone())), Txt::key(if marked { "ui.foundry_settlements.revival_unmark" } else { "ui.foundry_settlements.revival_mark" }), None, click, true, marked);
}

fn page<'a>(b: Rows<'a>, title: Txt) -> Sheet<'a> {
    Sheet { rows: b, title, sub: Txt::lit(""), tab: NO_TAB, row_h: 20, back: Screen::Camp, body: Body::Bench }
}

pub(super) fn corpse_page(mut b: Rows<'_>, id: u32) -> Option<Sheet<'_>> {
    let corpse = b.camp.corpses.iter().find(|c| c.id == id && c.placed)?;
    let title = Txt::lit(corpse.name.clone());
    revival_button(&mut b, corpse);
    Some(page(b, title))
}

pub(super) fn memorials_page(mut b: Rows<'_>) -> Sheet<'_> {
    for memorial in &b.camp.memorials {
        let mut matches = b.camp.corpses.iter().filter(|c| c.name == memorial.name && c.died == memorial.died);
        if let Some(corpse) = matches.next().filter(|_| matches.next().is_none() && memorial.revived.is_none()) {
            if corpse.placed && b.camp.can_revive_corpse(corpse.id).is_ok() {
                revival_button(&mut b, corpse);
                continue;
            }
        }
        b.push(Row::text(Txt::lit(memorial.name.clone()), Tone::Muted));
    }
    page(b, Txt::from(line!("screen.foundry_settlements.memorials", "Memorials")))
}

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
        revival_button(b, corpse);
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
