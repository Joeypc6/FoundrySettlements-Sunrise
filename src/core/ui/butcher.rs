//! The butcher table's window: this table's corpses and workers, the meat in stock and the camp's bills.

use super::paper::{Row, Rows, Tone};
use super::sheet::{NO_TAB, Sheet};
use super::view::{Body, Txt};
use crate::core::animals::butcher::{self, Bills};
use crate::core::camp::Camp;
use crate::core::screens::{Click, Live, Screen};
use crate::core::{Pos, Work};
use crate::line;

/// "Off" or "x meat" for the limit row.
fn limit_txt(bills: &Bills) -> Txt {
    if bills.meat_limit == 0 { Txt::key("ui.foundry_settlements.butcher_no_limit") } else { Txt::lit(bills.meat_limit.to_string()) }
}

/// Whether anyone takes cooking work, which butchering is.
fn has_butcher(camp: &Camp) -> bool {
    camp.colonists.iter().any(|c| c.prisoner.is_none() && c.child_until.is_none() && camp.effective_priority(c, Work::Cook).is_some())
}

/// The hints that say why nothing is being butchered, in the order they matter.
pub(crate) fn hints(camp: &Camp) -> Vec<Txt> {
    let mut out = Vec::new();
    if !camp.rt.animal_rules.animals {
        out.push(Txt::key("ui.foundry_settlements.butcher_hint_animals"));
    } else if !camp.rt.animal_rules.corpses {
        out.push(Txt::key("ui.foundry_settlements.butcher_hint_corpses"));
    }
    if !has_butcher(camp) {
        out.push(Txt::key("ui.foundry_settlements.butcher_hint_worker"));
    }
    if !camp.butcher_bills.on && !camp.butcher_bills.hides_on && !camp.butcher_bills.bones_on {
        out.push(Txt::key("ui.foundry_settlements.butcher_hint_off"));
    }
    out
}

pub(super) fn page<'a>(mut b: Rows<'a>, live: &Live, table: Pos) -> Sheet<'a> {
    let camp = b.camp;
    let meat: u32 = butcher::MEATS.iter().map(|m| live.stock.get(*m).copied().unwrap_or(0)).sum();
    let waiting = butcher::corpses_at(camp, table);
    b.push(Row::Header(Txt::key("ui.foundry_settlements.butcher_state")));
    b.push(Row::pair(Txt::key("ui.foundry_settlements.butcher_waiting"), Txt::lit(waiting.to_string())));
    b.push(Row::pair(Txt::key("ui.foundry_settlements.butcher_meat"), Txt::lit(meat.to_string())));
    let mut working = false;
    for c in butcher::workers_at(camp, table) {
        working = true;
        let args = vec![Txt::lit(c.name.clone()), Txt::lit(c.skill(Work::Cook).to_string())];
        b.push(Row::pair(Txt::key("ui.foundry_settlements.butcher_cook"), Txt::Template { en: "%s (%s)".into(), args }));
    }
    if !working && has_butcher(camp) {
        b.push(Row::text(Txt::key("ui.foundry_settlements.butcher_idle"), Tone::Muted));
    }
    for hint in hints(camp) {
        b.push(Row::text(hint, Tone::Bad));
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.butcher_bills")));
    let on = camp.butcher_bills.on;
    let label = Txt::key(if on { "ui.foundry_settlements.butcher_on" } else { "ui.foundry_settlements.butcher_off" });
    b.button(None, label, None, Click::ButcherBill { limit: false }, true, on);
    let limit = Click::ButcherBill { limit: true };
    let may = b.allowed(&limit);
    let tip = Some(Txt::key("ui.foundry_settlements.butcher_limit_tip"));
    b.button(Some(Txt::key("ui.foundry_settlements.butcher_limit")), limit_txt(&camp.butcher_bills), tip, limit, may, camp.butcher_bills.meat_limit > 0);
    for (bones, on, target, label, stock_id) in [
        (false, camp.butcher_bills.hides_on, camp.butcher_bills.hides_limit, "ui.foundry_settlements.butcher_hides", "minecraft:leather"),
        (true, camp.butcher_bills.bones_on, camp.butcher_bills.bones_limit, "ui.foundry_settlements.butcher_bones", "minecraft:bone"),
    ] {
        let switch = Click::ButcherStockBill { bones, limit: false };
        b.button(Some(Txt::key(label)), Txt::key(if on { "ui.foundry_settlements.butcher_enabled" } else { "ui.foundry_settlements.butcher_disabled" }), None, switch, true, on);
        let limit = Click::ButcherStockBill { bones, limit: true };
        b.button(Some(Txt::key("ui.foundry_settlements.butcher_stock_limit")), Txt::ratio(live.stock.get(stock_id).copied().unwrap_or(0), target), None, limit, true, on);
    }
    Sheet {
        rows: b,
        title: Txt::from(line!("butcher.foundry_settlements.title", "%s - butcher table", &camp.name)),
        sub: Txt::from(line!("butcher.foundry_settlements.waiting", "Corpses waiting: %s", waiting)),
        tab: NO_TAB,
        row_h: 20,
        back: Screen::Camp,
        body: Body::Bench,
    }
}
