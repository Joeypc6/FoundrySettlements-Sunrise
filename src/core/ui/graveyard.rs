//! The graveyard hut's section of the hut page: its dead (MineColonies' resting citizens), latest first.

use super::hut;
use super::paper::{Row, RowButton, Rows, Tone};
use super::registry::SectionDef;
use super::view::Txt;
use crate::core::camp::{Camp, Workplace};
use crate::core::corpses::{Corpse, Origin};
use crate::core::permissions::Action;
use crate::core::Slot;
use crate::core::revival::{side_effect_chance, ReviveError, SERUM_ITEM};
use crate::core::screens::{Click, Live, Screen};
use super::sheet::{Sheet, NO_TAB};
use super::view::Body;
use crate::line;

const PACK_SLOTS: usize = 15;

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
    strip_buttons(&mut b, corpse);
    loot(&mut b, corpse, live);
    Some(page(b, title))
}

fn strip_buttons(b: &mut Rows, corpse: &Corpse) {
    let (rule, kept) = (b.camp.strip_before_bury, corpse.kept_dressed());
    let label = Txt::key(if rule { "ui.foundry_settlements.strip_rule_on" } else { "ui.foundry_settlements.strip_rule_off" });
    b.button(None, label, None, Click::StripRule { on: !rule }, true, rule);
    b.button(None, Txt::key("ui.foundry_settlements.dont_strip"), None, Click::DontStrip { corpse: corpse.id, on: !kept }, true, kept);
}

fn loot(b: &mut Rows, corpse: &Corpse, live: &Live) {
    let may_take = b.camp.admits(b.viewer) && b.camp.can(b.viewer, Action::TossItem);
    if may_take && !live.corpse_loot.is_empty() {
        b.button(None, Txt::key("ui.foundry_settlements.corpse_take_all"), None, Click::CorpseTakeAll { corpse: corpse.id }, true, false);
    }
    let gear = corpse.gear.len();
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_gear")));
    for slot in [Slot::MainHand, Slot::OffHand, Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet] {
        let label = Txt::from(crate::core::screens::slot_line(slot));
        match corpse.gear.iter().position(|g| g.slot == Some(slot)).filter(|&i| i < live.corpse_loot.len()) {
            Some(i) => stack_row(b, corpse.id, i, label, live, may_take),
            None => b.push(Row::Pair { left: label, right: Txt::key("ui.foundry_settlements.inventory_empty"), tone: Tone::Muted }),
        }
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.body_tab_inventory")));
    for n in 0..PACK_SLOTS.max(live.corpse_loot.len().saturating_sub(gear)) {
        let number = Txt::lit((n + 1).to_string());
        if gear + n < live.corpse_loot.len() {
            stack_row(b, corpse.id, gear + n, number, live, may_take);
        } else {
            b.push(Row::Pair { left: number, right: Txt::key("ui.foundry_settlements.inventory_empty"), tone: Tone::Muted });
        }
    }
}

fn stack_row(b: &mut Rows, corpse: u32, slot: usize, label: Txt, live: &Live, may_take: bool) {
    let (item, count, snapshot) = &live.corpse_loot[slot];
    let button = RowButton { label: Txt::key("ui.foundry_settlements.corpse_take"), tip: None, right: false, enabled: snapshot.is_some(), marked: false };
    let row = Row::Goods { icon: item.clone(), title: Txt::lit(item.clone()), sub: label, value: Txt::lit(format!("x{count}")), tone: Tone::Ink, buttons: if may_take { vec![button] } else { vec![] }, tip: None };
    match snapshot.clone().filter(|_| may_take) {
        Some(snapshot) => b.act(row, Click::CorpseTake { corpse, slot, snapshot }),
        None => b.push(row),
    }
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
