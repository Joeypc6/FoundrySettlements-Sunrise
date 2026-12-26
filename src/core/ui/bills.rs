//! #849: the production bills: every bench's list, what can be added, and one bill's settings.

use super::paper::{Row, RowButton, Rows, Tone};
use super::registry::{SectionDef, TabCtx};
use super::sheet::{NO_TAB, Sheet};
use super::view::{Body, Txt};
use crate::core::bills::{Bench, BillClick, BillMode, OutputMode, ProductionBill};
use crate::core::screens::{Click, Screen};
use crate::line;

fn sheet<'a>(rows: Rows<'a>, title: Txt, back: Screen) -> Sheet<'a> {
    let sub = Txt::lit(rows.camp.name.clone());
    Sheet { rows, title, sub, tab: NO_TAB, row_h: 20, back, body: Body::Bench }
}

/// The icon and name of what a bench's `item` stands for; a husk is named by the work, not the steel.
fn made(bench: Bench, item: &str) -> (String, Txt) {
    match crate::core::fabrication::product(item).filter(|_| bench == Bench::Fabrication) {
        Some(def) if def.dismantles() => (def.shown().to_owned(), super::bench::title(&def)),
        Some(def) => (def.item().to_owned(), Txt::item(def.item())),
        None => (item.to_owned(), Txt::item(item)),
    }
}

fn amount(b: &Rows, bill: &ProductionBill) -> Txt {
    match bill.mode {
        BillMode::DoXTimes(n) => Txt::lit(format!("x{n}")),
        BillMode::DoUntilCount { target, .. } => Txt::ratio(b.camp.bill_stock_of(bill.output()).unwrap_or(0), target),
        BillMode::DoForever => Txt::from(line!("bill.foundry_settlements.mode_forever", "Forever")),
    }
}

pub(super) fn page(mut b: Rows<'_>, only: Option<Bench>) -> Sheet<'_> {
    let camp = b.camp;
    for bench in Bench::ALL.into_iter().filter(|x| only.is_none_or(|o| o == *x)) {
        b.push(Row::Header(Txt::from(bench.line())));
        for bill in camp.bills.of(bench) {
            let open = RowButton { label: Txt::from(line!("bill.foundry_settlements.details", "Details")), tip: None, right: false, enabled: true, marked: false };
            let (icon, title) = made(bench, &bill.item);
            let row = Row::Goods {
                icon,
                title,
                sub: Txt::from(camp.bill_state(bill)),
                value: amount(&b, bill),
                tone: if bill.suspended { Tone::Off } else { Tone::Muted },
                buttons: vec![open],
                tip: None,
            };
            b.act(row, Click::Open(Screen::Bill(bill.id)));
        }
        if camp.bills.of(bench).next().is_none() {
            b.push(Row::text(Txt::from(line!("bill.foundry_settlements.none", "No bills")), Tone::Muted));
        }
        let may = b.allowed(&Click::Bill(BillClick::Suspend { id: 0 }));
        b.button(None, Txt::from(line!("bill.foundry_settlements.add", "Add a bill")), None, Click::Open(Screen::BillAdd(bench)), may, false);
    }
    let back = match only {
        None => Screen::Orders,
        Some(Bench::Fabrication) => Screen::Bench,
        Some(_) => Screen::Bills(None),
    };
    sheet(b, Txt::from(line!("bill.foundry_settlements.title", "Production bills")), back)
}

pub(super) fn add_page(mut b: Rows<'_>, bench: Bench) -> Sheet<'_> {
    for item in bench.catalog() {
        let (icon, title) = made(bench, item);
        let click = Click::Bill(BillClick::Add { bench, item: item.to_owned() });
        let add = RowButton { label: Txt::from(line!("bill.foundry_settlements.add_short", "Add")), tip: None, right: false, enabled: b.allowed(&click), marked: b.camp.bills.of(bench).any(|x| x.item == item) };
        let row = Row::Goods { icon, title, sub: Txt::lit(""), value: Txt::lit(""), tone: Tone::Muted, buttons: vec![add], tip: None };
        b.act(row, click);
    }
    sheet(b, Txt::from(bench.line()), Screen::Bills(Some(bench)))
}

/// A number with its + and -.
fn spin(b: &mut Rows, icon: &str, title: crate::core::Line, value: u32, click: BillClick) {
    let click = Click::Bill(click);
    let enabled = b.allowed(&click);
    let button = |label: &str, right| RowButton { label: Txt::lit(label), tip: None, right, enabled, marked: false };
    let row = Row::Goods { icon: icon.to_owned(), title: Txt::from(title), sub: Txt::lit(""), value: Txt::lit(value.to_string()), tone: Tone::Ink, buttons: vec![button("+", false), button("-", true)], tip: None };
    b.act(row, click);
}

pub(super) fn bill_page(mut b: Rows<'_>, id: u32) -> Option<Sheet<'_>> {
    let camp = b.camp;
    let bill = camp.bills.get(id)?;
    let (item, bench) = (bill.output(), bill.bench);
    b.push(Row::text(Txt::from(camp.bill_state(bill)), Tone::Ink));
    let on_off = |on: bool| Txt::from(if on { line!("bill.foundry_settlements.on", "On") } else { line!("bill.foundry_settlements.off", "Off") });
    let mode = match bill.mode {
        BillMode::DoXTimes(_) => line!("bill.foundry_settlements.mode_times", "A number of times"),
        BillMode::DoUntilCount { .. } => line!("bill.foundry_settlements.mode_until", "Until you have"),
        BillMode::DoForever => line!("bill.foundry_settlements.mode_forever", "Forever"),
    };
    b.button(Some(Txt::from(line!("bill.foundry_settlements.repeat", "Repeat"))), Txt::from(mode), None, Click::Bill(BillClick::Mode { id }), true, false);
    match bill.mode {
        BillMode::DoXTimes(n) => spin(&mut b, item, line!("bill.foundry_settlements.times", "Times left"), n, BillClick::Count { id }),
        BillMode::DoUntilCount { target, pause_when_satisfied, unpause_at, .. } => {
            spin(&mut b, item, line!("bill.foundry_settlements.target", "Stock to reach"), target, BillClick::Count { id });
            b.button(Some(Txt::from(line!("bill.foundry_settlements.pause", "Pause when reached"))), on_off(pause_when_satisfied), None, Click::Bill(BillClick::Pause { id }), true, pause_when_satisfied);
            if pause_when_satisfied {
                spin(&mut b, item, line!("bill.foundry_settlements.unpause", "Go on at"), unpause_at, BillClick::Unpause { id });
            }
        }
        BillMode::DoForever => {}
    }
    b.button(Some(Txt::from(line!("bill.foundry_settlements.suspend", "Suspended"))), on_off(bill.suspended), None, Click::Bill(BillClick::Suspend { id }), true, bill.suspended);
    let place = camp.bills.of(bench).position(|x| x.id == id).unwrap_or(0);
    let count = camp.bills.of(bench).count();
    b.push(Row::pair(Txt::from(line!("bill.foundry_settlements.place", "Place in the list")), Txt::ratio(place + 1, count)));
    b.button(None, Txt::from(line!("bill.foundry_settlements.up", "Move up")), None, Click::Bill(BillClick::Move { id, up: true }), place > 0, false);
    b.button(None, Txt::from(line!("bill.foundry_settlements.down", "Move down")), None, Click::Bill(BillClick::Move { id, up: false }), place + 1 < count, false);

    b.push(Row::Header(Txt::from(line!("bill.foundry_settlements.workers", "Workers"))));
    let who = match bill.assigned_worker {
        None => Txt::from(line!("bill.foundry_settlements.anyone", "Anyone")),
        Some(w) => camp.colonists.iter().find(|c| c.id == w).map_or_else(|| Txt::from(line!("bill.foundry_settlements.gone", "Someone who left")), |c| Txt::lit(c.name.clone())),
    };
    b.button(Some(Txt::from(line!("bill.foundry_settlements.worker", "Worker"))), who, None, Click::Bill(BillClick::Worker { id }), true, false);
    spin(&mut b, item, line!("bill.foundry_settlements.min_skill", "Lowest skill"), bill.min_skill.into(), BillClick::MinSkill { id });
    spin(&mut b, item, line!("bill.foundry_settlements.max_skill", "Highest skill"), bill.max_skill.into(), BillClick::MaxSkill { id });

    b.push(Row::Header(Txt::from(line!("bill.foundry_settlements.ingredients", "Ingredients"))));
    let filter = &bill.allowed_ingredients;
    let radius = filter.radius.map_or_else(|| line!("bill.foundry_settlements.radius_any", "Any distance"), |r| line!("bill.foundry_settlements.radius", "%s blocks", r));
    b.button(Some(Txt::from(line!("bill.foundry_settlements.fetch_from", "Fetch from"))), Txt::from(radius), None, Click::Bill(BillClick::Radius { id }), true, false);
    for rule in filter.allow.iter().map(|x| line!("bill.foundry_settlements.only", "Only: %s", x)).chain(filter.deny.iter().filter(|x| x.starts_with('#')).map(|x| line!("bill.foundry_settlements.never", "Never: %s", x))) {
        b.push(Row::text(Txt::from(rule), Tone::Muted));
    }
    for ingredient in camp.bill_ingredients(bill) {
        let denied = filter.deny.contains(&ingredient);
        let label = if denied { line!("bill.foundry_settlements.denied", "Not used") } else { line!("bill.foundry_settlements.allowed", "Used") };
        let click = Click::Bill(BillClick::Ingredient { id, item: ingredient.clone() });
        let button = RowButton { label: Txt::from(label), tip: None, right: false, enabled: b.allowed(&click), marked: !denied };
        let row = Row::Goods { icon: ingredient.clone(), title: Txt::item(&ingredient), sub: Txt::lit(""), value: Txt::lit(""), tone: if denied { Tone::Off } else { Tone::Ink }, buttons: vec![button], tip: None };
        b.act(row, click);
    }

    b.push(Row::Header(Txt::from(line!("bill.foundry_settlements.product", "Product"))));
    let output = match bill.output_mode {
        OutputMode::TakeToBestStockpile => line!("bill.foundry_settlements.to_stockpile", "To the stockpile"),
        OutputMode::DropOnFloor => line!("bill.foundry_settlements.on_floor", "Leave on the floor"),
    };
    b.button(Some(Txt::from(line!("bill.foundry_settlements.output", "Take it"))), Txt::from(output), None, Click::Bill(BillClick::Output { id }), true, false);
    b.button(None, Txt::from(line!("bill.foundry_settlements.delete", "Delete the bill")), None, Click::Bill(BillClick::Delete { id }), true, false);
    Some(sheet(b, made(bench, &bill.item).1, Screen::Bills(Some(bench))))
}

/// The button other pages open the bills with.
pub(super) fn open_button(b: &mut Rows, bench: Option<Bench>) {
    b.button(None, Txt::from(line!("bill.foundry_settlements.title", "Production bills")), None, Click::Open(Screen::Bills(bench)), true, false);
}

fn hut_bench(ctx: &TabCtx) -> Option<Bench> {
    ctx.hut().and_then(|w| Bench::of_work(w.work))
}

pub const ORDERS: SectionDef = SectionDef { tab: super::sheet::ORDERS.id, order: 895, header: None, visible: |_| true, build: |b, _| open_button(b, None) };

pub const HUT: SectionDef = SectionDef { tab: super::hut::HOME.id, order: 500, header: None, visible: |c| hut_bench(c).is_some(), build: |b, c| open_button(b, hut_bench(c)) };
