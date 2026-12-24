//! The butcher table's window: this table's corpses, stock and workers, and the camp's bills.

use super::paper::{Row, Rows, Tone};
use super::sheet::{NO_TAB, Sheet};
use super::view::{Body, Txt};
use crate::core::animals::butcher::{self, Bills};
use crate::core::camp::{Camp, Colonist};
use crate::core::screens::{Click, Live, Screen};
use crate::core::{Counts, Line, Pos, Work, World, manhattan};
use crate::line;

/// Blocks from the table within which a container counts as stock near it.
const NEAR: u32 = 16;
/// What butchering puts in stock.
const PRODUCE: [&str; 2] = ["minecraft:leather", "minecraft:bone"];
/// Assigned butchers listed at most.
const LISTED: usize = 3;

fn produce() -> impl Iterator<Item = &'static str> {
    butcher::MEATS.into_iter().chain(PRODUCE)
}

/// Meat, hides and bones in the colony's containers near `table`.
pub fn nearby_stock(camp: &Camp, w: &dyn World, table: Pos) -> Counts {
    let mut out = Counts::new();
    for p in camp.supply_containers(w).into_iter().filter(|p| manhattan(*p, table) <= NEAR) {
        for (item, n) in w.container(p).unwrap_or_default() {
            if produce().any(|k| k == item) {
                *out.entry(item).or_default() += n;
            }
        }
    }
    out
}

fn can_butcher(camp: &Camp, c: &Colonist) -> bool {
    c.prisoner.is_none() && c.child_until.is_none() && camp.effective_priority(c, Work::Cook).is_some()
}

/// Who butchers: the hired cooks, else those with cooking work on, the most eager and skilled first.
fn assigned(camp: &Camp) -> Vec<&Colonist> {
    let mut out: Vec<&Colonist> = camp.colonists.iter().filter(|c| can_butcher(camp, c)).collect();
    if out.iter().any(|c| c.hired == Some(Work::Cook)) {
        out.retain(|c| c.hired == Some(Work::Cook));
    }
    out.sort_by_key(|c| (camp.effective_priority(c, Work::Cook), std::cmp::Reverse(c.skill(Work::Cook))));
    out.truncate(LISTED);
    out
}

fn cook_row(c: &Colonist, label: &str) -> Row {
    let args = vec![Txt::lit(c.name.clone()), Txt::lit(c.skill(Work::Cook).to_string())];
    Row::pair(Txt::key(label), Txt::Template { en: "%s (%s)".into(), args })
}

/// "Off" or "x meat" for the limit row.
fn limit_txt(bills: &Bills) -> Txt {
    if bills.meat_limit == 0 { Txt::key("ui.foundry_settlements.butcher_no_limit") } else { Txt::lit(bills.meat_limit.to_string()) }
}

/// The hints that say why nothing is being butchered, in the order they matter.
pub(crate) fn hints(camp: &Camp) -> Vec<Txt> {
    let mut out = Vec::new();
    if !camp.rt.animal_rules.animals {
        out.push(Txt::key("ui.foundry_settlements.butcher_hint_animals"));
    } else if !camp.rt.animal_rules.corpses {
        out.push(Txt::key("ui.foundry_settlements.butcher_hint_corpses"));
    }
    if assigned(camp).is_empty() {
        out.push(Txt::key("ui.foundry_settlements.butcher_hint_worker"));
    }
    if !camp.butcher_bills.on && !camp.butcher_bills.hides_on && !camp.butcher_bills.bones_on {
        out.push(Txt::key("ui.foundry_settlements.butcher_hint_off"));
    }
    out
}

/// The bills as the server holds them (1 on, 0 off), for `/foundry debug bills`.
pub fn bills_report(camp: &Camp) -> Line {
    let b = &camp.butcher_bills;
    line!(
        "message.foundry_settlements.debug_bills",
        "Butcher bills: meat %s limit %s, hides %s target %s, bones %s target %s.",
        u8::from(b.on),
        b.meat_limit,
        u8::from(b.hides_on),
        b.hides_limit,
        u8::from(b.bones_on),
        b.bones_limit
    )
}

pub(super) fn page<'a>(mut b: Rows<'a>, live: &Live, table: Pos) -> Sheet<'a> {
    let camp = b.camp;
    let meat: u32 = butcher::MEATS.iter().map(|m| live.stock.get(*m).copied().unwrap_or(0)).sum();
    let waiting = butcher::corpses_at(camp, table);
    b.push(Row::Header(Txt::key("ui.foundry_settlements.butcher_state")));
    b.push(Row::pair(Txt::key("ui.foundry_settlements.butcher_waiting"), Txt::lit(waiting.to_string())));
    b.push(Row::pair(Txt::key("ui.foundry_settlements.butcher_meat"), Txt::lit(meat.to_string())));
    let working: Vec<&Colonist> = butcher::workers_at(camp, table).collect();
    for c in &working {
        b.push(cook_row(c, "ui.foundry_settlements.butcher_working"));
    }
    let cooks = assigned(camp);
    if working.is_empty() && !cooks.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.butcher_idle"), Tone::Muted));
    }
    for c in cooks.into_iter().filter(|c| !working.iter().any(|w| w.id == c.id)) {
        b.push(cook_row(c, "ui.foundry_settlements.butcher_cook"));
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
    b.push(Row::Header(Txt::key("ui.foundry_settlements.butcher_nearby")));
    for item in produce() {
        if let Some(n) = live.nearby_stock.get(item) {
            b.push(Row::pair(Txt::item(item), Txt::lit(n.to_string())));
        }
    }
    if live.nearby_stock.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.butcher_nearby_none"), Tone::Muted));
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
