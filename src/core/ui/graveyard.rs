//! The graveyard hut's section of the hut page: its dead (MineColonies' resting citizens), latest first.

use super::hut;
use super::paper::{Row, Rows, Tone};
use super::registry::SectionDef;
use super::view::Txt;
use crate::core::camp::{Camp, Workplace};
use crate::core::corpses::{Corpse, Origin};
use crate::core::revival::{side_effect_chance, ReviveError, SERUM_ITEM};
use crate::core::screens::{Click, Live, Screen};
use super::sheet::{Sheet, NO_TAB};
use super::view::Body;
use crate::line;

fn revivable(camp: &Camp, corpse: &Corpse) -> bool {
    corpse.placed && match camp.can_revive_corpse(corpse.id) {
        Ok(_) => true,
        Err(ReviveError::Dessicated) => corpse.origin == Origin::Colonist,
        Err(_) => false,
    }
}

fn revival_button(b: &mut Rows, corpse: &Corpse, live: &Live) {
    if !revivable(b.camp, corpse) { return; }
    let marked = b.camp.revival_marks.contains(&corpse.id);
    let click = Click::RevivalMark { corpse: corpse.id, pos: corpse.pos, mark: !marked };
    let gone = b.camp.can_revive_corpse(corpse.id).is_err();
    let refusal = if !b.allowed(&click) {
        Some(Txt::key("ui.foundry_settlements.no_rights"))
    } else if gone {
        Some(Txt::from(ReviveError::Dessicated.line()))
    } else if !marked && live.stock.get(SERUM_ITEM).is_none_or(|&n| n == 0) {
        Some(Txt::key("ui.foundry_settlements.revival_no_serum"))
    } else {
        None
    };
    let lead = if gone {
        Txt::lit(corpse.name.clone())
    } else {
        let risk = if b.camp.rt.rules.revival_side_effects { side_effect_chance(corpse.rot) } else { 0.0 };
        let pct = (risk * 100.0).round() as u32;
        Txt::Key { key: "ui.foundry_settlements.revival_risk".into(), args: vec![Txt::lit(corpse.name.clone()), Txt::lit(pct.to_string())] }
    };
    let label = Txt::key(if marked { "ui.foundry_settlements.revival_unmark" } else { "ui.foundry_settlements.revival_mark" });
    let ok = refusal.is_none();
    b.button(Some(lead), label, refusal, click, ok, marked);
}

fn page<'a>(b: Rows<'a>, title: Txt) -> Sheet<'a> {
    Sheet { rows: b, title, sub: Txt::lit(""), tab: NO_TAB, row_h: 20, back: Screen::Camp, body: Body::Bench }
}

pub(super) fn corpse_page<'a>(mut b: Rows<'a>, id: u32, live: &Live) -> Option<Sheet<'a>> {
    let corpse = b.camp.corpses.iter().find(|c| c.id == id && c.placed)?;
    let title = Txt::lit(corpse.name.clone());
    revival_button(&mut b, corpse, live);
    Some(page(b, title))
}

pub(super) fn memorials_page<'a>(mut b: Rows<'a>, live: &Live) -> Sheet<'a> {
    for memorial in &b.camp.memorials {
        let mut matches = b.camp.corpses.iter().filter(|c| c.name == memorial.name && c.died == memorial.died);
        if let Some(corpse) = matches.next().filter(|_| matches.next().is_none() && memorial.revived.is_none()) {
            if revivable(b.camp, corpse) {
                revival_button(&mut b, corpse, live);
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
            resting(b, w, x.live)
        }
    },
};

fn resting(b: &mut Rows, w: &Workplace, live: &Live) {
    let camp = b.camp;
    for corpse in &camp.corpses {
        revival_button(b, corpse, live);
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
