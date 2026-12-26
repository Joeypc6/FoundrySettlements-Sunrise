//! The butcher table's window: this table's corpses, stock and workers, and the camp's bills.

use super::paper::{Opt, Row, Rows, Tile, Tone};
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

fn cook_row(b: &mut Rows, c: &Colonist, about: &str, tone: Tone) {
    let skill = Txt::Key { key: "ui.foundry_settlements.work_skill".into(), args: vec![Txt::from(Work::Cook.title_line()), Txt::lit(c.skill(Work::Cook).to_string())] };
    let sub = Txt::Template { en: "%s - %s".into(), args: vec![Txt::key(about), skill] };
    b.entry(super::state::face(c.mood), Txt::lit(c.name.clone()), sub, tone, None, Vec::new());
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
    let card = |icon: &str, key: &str, n: u32| (Tile::new(icon, Txt::key(key), Txt::lit(n.to_string())).tone(if n == 0 { Tone::Muted } else { Tone::Ink }), Click::Nothing);
    b.tiles(2, vec![card("minecraft:bone", "ui.foundry_settlements.butcher_waiting", waiting as u32), card("minecraft:beef", "ui.foundry_settlements.butcher_meat", meat)]);
    for hint in hints(camp) {
        b.entry("minecraft:barrier", hint, Txt::lit(""), Tone::Bad, None, Vec::new());
    }
    let working: Vec<&Colonist> = butcher::workers_at(camp, table).collect();
    for c in &working {
        cook_row(&mut b, c, "ui.foundry_settlements.butcher_working", Tone::Good);
    }
    let cooks = assigned(camp);
    if working.is_empty() && !cooks.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.butcher_idle"), Tone::Muted));
    }
    for c in cooks.into_iter().filter(|c| !working.iter().any(|w| w.id == c.id)) {
        cook_row(&mut b, c, "ui.foundry_settlements.butcher_cook", Tone::Muted);
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.butcher_bills")));
    let bills = &camp.butcher_bills;
    let tip = || Txt::key("ui.foundry_settlements.butcher_limit_tip");
    let label = Txt::key(if bills.on { "ui.foundry_settlements.butcher_on" } else { "ui.foundry_settlements.butcher_off" });
    b.entry("minecraft:iron_axe", label, Txt::lit(""), Tone::Muted, None, vec![Opt::switch(bills.on, Click::ButcherBill { limit: false })]);
    let limit = Opt::new(limit_txt(bills), Click::ButcherBill { limit: true }).tip(tip()).marked(bills.meat_limit > 0);
    b.entry("minecraft:beef", Txt::key("ui.foundry_settlements.butcher_limit"), Txt::lit(""), Tone::Muted, Some(tip()), vec![limit]);
    for (bones, on, target, label, stock_id) in [
        (false, bills.hides_on, bills.hides_limit, "ui.foundry_settlements.butcher_hides", "minecraft:leather"),
        (true, bills.bones_on, bills.bones_limit, "ui.foundry_settlements.butcher_bones", "minecraft:bone"),
    ] {
        let stock = Txt::ratio(live.stock.get(stock_id).copied().unwrap_or(0), target);
        b.entry(stock_id, Txt::key(label), Txt::key("ui.foundry_settlements.butcher_stock_limit"), Tone::Muted, None, vec![
            Opt::new(stock, Click::ButcherStockBill { bones, limit: true }).tip(Txt::key("ui.foundry_settlements.butcher_stock_tip")),
            Opt::switch(on, Click::ButcherStockBill { bones, limit: false }),
        ]);
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.butcher_nearby")));
    b.tiles(3, produce().filter_map(|item| Some((Tile::new(item, Txt::item(item), Txt::lit(live.nearby_stock.get(item)?.to_string())), Click::Nothing))).collect());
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
